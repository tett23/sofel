#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    clippy::arithmetic_side_effects,
    clippy::panic
)]
//! `sofel_svg::file::parse` reads general static SVG files in f64
//! (root ADR 0200 I1-I7, and root ADR 0201 I3-I9).
use sofel_svg::file::{
    Bounds, Document, ElementKind, Error, ErrorKind, FillRule, LinearGradient, Paint, Point,
    RadialGradient, Segment, Shape, Spread, StopColor, Units, ViewBox, parse,
};

const IDENTITY: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn ok(svg: &str) -> Document {
    parse(svg.as_bytes()).unwrap_or_else(|e| panic!("{svg}: {e:?}"))
}

fn err(svg: &str) -> Error {
    match parse(svg.as_bytes()) {
        Ok(doc) => panic!("{svg}: Ok({doc:?})"),
        Err(e) => e,
    }
}

/// One shape in a 10×10 document.
fn shape(body: &str) -> Shape {
    let doc = ok(&format!(r#"<svg viewBox="0 0 10 10">{body}</svg>"#));
    assert_eq!(doc.shapes.len(), 1, "{body}");
    doc.shapes.into_iter().next().unwrap()
}

fn points(segments: &[Segment]) -> Vec<Point> {
    segments
        .iter()
        .flat_map(|s| match *s {
            Segment::Move(p) | Segment::Line(p) => vec![p],
            Segment::Quad(a, b) => vec![a, b],
            Segment::Cubic(a, b, c) => vec![a, b, c],
            Segment::Close => vec![],
        })
        .collect()
}

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn bits(p: Point) -> (u64, u64) {
    (p.x.to_bits(), p.y.to_bits())
}

fn map(t: [f64; 6], p: Point) -> Point {
    let [a, b, c, d, e, f] = t;
    pt(a * p.x + c * p.y + e, b * p.x + d * p.y + f)
}

fn check_error(e: &Error, kind: ErrorKind, element: &str, attribute: Option<&str>) {
    assert_eq!(e.kind, kind, "{e:?}");
    assert_eq!(e.element, element, "{e:?}");
    assert_eq!(e.attribute.as_deref(), attribute, "{e:?}");
}

// I1

#[test]
fn adr0200_i1_path_points_are_the_written_f64_values() {
    for (d, x, y) in [
        ("M0.1 0.2", "0.1", "0.2"),
        ("M16777217 0", "16777217", "0"),
        ("M1e-7,3.4028236e38", "1e-7", "3.4028236e38"),
    ] {
        let s = shape(&format!(r#"<path d="{d}"/>"#));
        assert_eq!(s.element, ElementKind::Path);
        assert_eq!(s.transform, IDENTITY);
        let [Segment::Move(p)] = s.segments.as_slice() else {
            panic!("{:?}", s.segments)
        };
        assert_eq!(
            bits(*p),
            (
                x.parse::<f64>().unwrap().to_bits(),
                y.parse::<f64>().unwrap().to_bits()
            ),
            "{d}"
        );
    }
}

#[test]
fn adr0200_i1_every_command_keeps_absolute_coordinates() {
    let s = shape(
        r#"<path d="M0.1 0.2 L0.3 0.4 H0.5 V0.6 Q0.7 0.8 0.9 1.1 C1.2 1.3 1.4 1.5 1.6 1.7 Z"/>"#,
    );
    let want = [
        Segment::Move(pt(0.1, 0.2)),
        Segment::Line(pt(0.3, 0.4)),
        Segment::Line(pt(0.5, 0.4)),
        Segment::Line(pt(0.5, 0.6)),
        Segment::Quad(pt(0.7, 0.8), pt(0.9, 1.1)),
        Segment::Cubic(pt(1.2, 1.3), pt(1.4, 1.5), pt(1.6, 1.7)),
        Segment::Close,
    ];
    assert_eq!(s.segments, want);
    assert_eq!(
        points(&s.segments)
            .into_iter()
            .map(bits)
            .collect::<Vec<_>>(),
        points(&want).into_iter().map(bits).collect::<Vec<_>>()
    );
}

#[test]
fn adr0200_i1_relative_and_reflected_commands_add_in_f64() {
    let s = shape(r#"<path d="m1 2 l0.1 0.2 z l3 4 s1 1 2 2 t1 0"/>"#);
    assert_eq!(
        s.segments,
        [
            Segment::Move(pt(1.0, 2.0)),
            Segment::Line(pt(1.0 + 0.1, 2.0 + 0.2)),
            Segment::Close,
            // After Z, the subpath starts at its first point.
            Segment::Line(pt(1.0 + 3.0, 2.0 + 4.0)),
            Segment::Cubic(pt(4.0, 6.0), pt(5.0, 7.0), pt(6.0, 8.0)),
            Segment::Quad(pt(6.0, 8.0), pt(7.0, 8.0)),
        ]
    );
}

// I2

#[test]
fn adr0200_i2_translate_adds_in_f64() {
    let s = shape(r#"<path transform="translate(0.1 0)" d="M0.2 0"/>"#);
    assert_eq!(s.transform, [1.0, 0.0, 0.0, 1.0, 0.1, 0.0]);
    assert_eq!(s.segments, [Segment::Move(pt(0.2 + 0.1, 0.0))]);
    assert_eq!(
        bits(points(&s.segments)[0]),
        ((0.2f64 + 0.1).to_bits(), 0.0f64.to_bits())
    );
}

#[test]
fn adr0200_i2_segments_are_the_geometry_mapped_by_the_transform() {
    for (element, body) in [
        (
            "path",
            r#"d="M1 2 L3 4 Q5 6 7 8 C1 3 5 7 9 1 A2 3 30 0 1 5 5 Z""#,
        ),
        ("rect", r#"x="1" y="2" width="5" height="3" rx="1""#),
        ("rect", r#"x="1" y="2" width="5" height="3""#),
        ("circle", r#"cx="3" cy="4" r="2""#),
        ("ellipse", r#"cx="3" cy="4" rx="2" ry="1""#),
        ("polygon", r#"points="1 2 3 4 5 1""#),
        ("polyline", r#"points="1,2 3,4 5,1""#),
    ] {
        let plain = shape(&format!("<{element} {body}/>"));
        let doc = ok(&format!(
            r##"<svg viewBox="0 0 10 10"><g transform="rotate(30) skewX(10)"><use href="#s" x="0.5" y="-1"/></g><defs><{element} id="s" transform="matrix(1.1 0.2 -0.3 0.9 5.5 -2.25)" {body}/></defs></svg>"##
        ));
        let mapped = &doc.shapes[0];
        let want: Vec<_> = points(&plain.segments)
            .into_iter()
            .map(|p| bits(map(mapped.transform, p)))
            .collect();
        let got: Vec<_> = points(&mapped.segments).into_iter().map(bits).collect();
        assert_eq!(got, want, "{element}");
        assert_eq!(mapped.bounds, plain.bounds, "{element}");
    }
}

#[test]
fn adr0200_i2_rect_with_rx_only_uses_rx_and_ry_clamped_to_half() {
    let s = shape(r#"<rect width="4" height="20" rx="5"/>"#);
    // Effective rx 2 and ry 5: the corner arcs end 2 in x and 5 in y from
    // each corner.
    let ends: Vec<Point> = s
        .segments
        .iter()
        .filter_map(|seg| match *seg {
            Segment::Move(p) | Segment::Line(p) | Segment::Cubic(_, _, p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(
        ends,
        [
            pt(2.0, 0.0),
            pt(2.0, 0.0),
            pt(4.0, 5.0),
            pt(4.0, 15.0),
            pt(2.0, 20.0),
            pt(2.0, 20.0),
            pt(0.0, 15.0),
            pt(0.0, 5.0),
            pt(2.0, 0.0),
        ]
    );
    let cubics = s
        .segments
        .iter()
        .filter(|seg| matches!(seg, Segment::Cubic(..)))
        .count();
    assert_eq!(cubics, 4);
    assert_eq!(s.segments.last(), Some(&Segment::Close));
    assert_eq!(
        s.bounds,
        Some(Bounds {
            min: pt(0.0, 0.0),
            max: pt(4.0, 20.0)
        })
    );
}

#[test]
fn adr0200_i2_rect_with_a_zero_radius_is_a_square_path() {
    for attrs in [r#"rx="5" ry="0""#, ""] {
        let s = shape(&format!(
            r#"<rect x="1" y="2" width="3" height="4" {attrs}/>"#
        ));
        assert_eq!(
            s.segments,
            [
                Segment::Move(pt(1.0, 2.0)),
                Segment::Line(pt(4.0, 2.0)),
                Segment::Line(pt(4.0, 6.0)),
                Segment::Line(pt(1.0, 6.0)),
                Segment::Close,
            ],
            "{attrs}"
        );
    }
}

#[test]
fn adr0200_i2_circle_and_ellipse_are_four_quarter_cubics() {
    for (body, rx, ry) in [
        (r#"<circle cx="3" cy="4" r="2"/>"#, 2.0, 2.0),
        (r#"<ellipse cx="3" cy="4" rx="2" ry="1"/>"#, 2.0, 1.0),
    ] {
        let s = shape(body);
        let [
            Segment::Move(start),
            Segment::Cubic(_, _, a),
            Segment::Cubic(_, _, b),
            Segment::Cubic(_, _, c),
            Segment::Cubic(_, _, d),
            Segment::Close,
        ] = s.segments.as_slice()
        else {
            panic!("{:?}", s.segments)
        };
        assert_eq!(*start, pt(3.0 + rx, 4.0));
        assert_eq!(*a, pt(3.0, 4.0 + ry));
        assert_eq!(*b, pt(3.0 - rx, 4.0));
        assert_eq!(*c, pt(3.0, 4.0 - ry));
        assert_eq!(*d, pt(3.0 + rx, 4.0));
        assert_eq!(
            s.bounds,
            Some(Bounds {
                min: pt(3.0 - rx, 4.0 - ry),
                max: pt(3.0 + rx, 4.0 + ry)
            })
        );
    }
}

#[test]
fn adr0200_i2_polygon_closes_and_polyline_does_not() {
    let polygon = shape(r#"<polygon points="1 2 3 4 5 1"/>"#);
    assert_eq!(polygon.element, ElementKind::Polygon);
    assert_eq!(
        polygon.segments,
        [
            Segment::Move(pt(1.0, 2.0)),
            Segment::Line(pt(3.0, 4.0)),
            Segment::Line(pt(5.0, 1.0)),
            Segment::Close,
        ]
    );
    let polyline = shape(r#"<polyline points="1,2,3,4 5 1"/>"#);
    assert_eq!(polyline.element, ElementKind::Polyline);
    assert_eq!(
        polyline.segments,
        [
            Segment::Move(pt(1.0, 2.0)),
            Segment::Line(pt(3.0, 4.0)),
            Segment::Line(pt(5.0, 1.0)),
        ]
    );
}

#[test]
fn adr0200_i2_rotate_uses_exact_quarter_turns() {
    let s = shape(r#"<path transform="rotate(90)" d="M1 0"/>"#);
    assert_eq!(s.transform, [0.0, 1.0, -1.0, 0.0, 0.0, 0.0]);
    let s = shape(r#"<path transform="rotate(-270 1 1)" d="M1 0"/>"#);
    assert_eq!(s.transform, [0.0, 1.0, -1.0, 0.0, 2.0, 0.0]);
    let s = shape(r#"<path transform="rotate(30)" d="M1 0"/>"#);
    let (sin, cos) = sofel_geom::sin_cos_f64(30f64.to_radians());
    assert_eq!(s.transform, [cos, sin, -sin, cos, 0.0, 0.0]);
    let s = shape(r#"<path transform="skewX(30) skewY(20)" d="M1 0"/>"#);
    let (tx, ty) = (
        sofel_geom::tan_f64(30f64.to_radians()),
        sofel_geom::tan_f64(20f64.to_radians()),
    );
    assert_eq!(s.transform, [1.0 + tx * ty, ty, tx, 1.0, 0.0, 0.0]);
}

// I3

#[test]
fn adr0200_i3_a_270_degree_arc_is_three_cubics_ending_at_the_written_point() {
    let s = shape(r#"<path d="M10 0 A10 10 0 1 0 0 10"/>"#);
    let cubics: Vec<_> = s
        .segments
        .iter()
        .filter_map(|seg| match *seg {
            Segment::Cubic(_, _, p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(cubics.len(), 3, "{:?}", s.segments);
    assert_eq!(s.segments.len(), 4);
    assert_eq!(bits(*cubics.last().unwrap()), bits(pt(0.0, 10.0)));
    // Each piece spans at most 90 degrees: its chord is at most r·√2.
    let mut from = pt(10.0, 0.0);
    for p in cubics {
        let chord = ((p.x - from.x).powi(2) + (p.y - from.y).powi(2)).sqrt();
        assert!(chord <= 10.0 * 2f64.sqrt() * (1.0 + 1e-12), "{chord}");
        from = p;
    }
}

#[test]
fn adr0200_i3_arc_pieces_never_exceed_a_quarter_turn() {
    for d in [
        "M0 0 A4 4 0 0 1 4 4",
        "M0 0 A4 4 0 1 1 4 4",
        "M0 0 a4 4 0 1 0 4 4",
        "M0 0 A1 2 37 1 1 30 40",
        "M0 0 A5 5 0 0 1 10 0",
        "M0 0 A5 5 0 1 1 10 0",
    ] {
        let s = shape(&format!(r#"<path d="{d}"/>"#));
        let n = s
            .segments
            .iter()
            .filter(|seg| matches!(seg, Segment::Cubic(..)))
            .count();
        assert!((1..=4).contains(&n), "{d}: {n}");
        let Some(Segment::Cubic(_, _, end)) = s.segments.last() else {
            panic!("{d}")
        };
        let written = d.split_whitespace().rev().take(2).collect::<Vec<_>>();
        assert_eq!(end.y, written[0].parse::<f64>().unwrap(), "{d}");
        assert_eq!(end.x, written[1].parse::<f64>().unwrap(), "{d}");
    }
    // A zero radius is a line, and the same end point adds nothing.
    let s = shape(r#"<path d="M0 0 A0 4 0 0 1 4 4 A4 4 0 1 1 4 4"/>"#);
    assert_eq!(
        s.segments,
        [Segment::Move(pt(0.0, 0.0)), Segment::Line(pt(4.0, 4.0))]
    );
}

// I4

#[test]
fn adr0200_i4_shapes_follow_document_order_with_use_expanded_in_place() {
    let doc = ok(
        r##"<svg viewBox="0 0 10 10"><rect width="1" height="1"/><use href="#c" x="2"/><path d="M0 0"/><defs><circle id="c" r="1"/></defs></svg>"##,
    );
    let kinds: Vec<_> = doc.shapes.iter().map(|s| s.element).collect();
    assert_eq!(
        kinds,
        [ElementKind::Rect, ElementKind::Circle, ElementKind::Path]
    );
    assert_eq!(doc.shapes[1].transform, [1.0, 0.0, 0.0, 1.0, 2.0, 0.0]);
}

#[test]
fn adr0200_i4_nested_use_adds_both_offsets() {
    let doc = ok(
        r##"<svg viewBox="0 0 10 10"><defs><rect id="r" width="1" height="1"/><use id="inner" href="#r" x="2" y="3"/></defs><use href="#inner" x="10" y="20"/></svg>"##,
    );
    assert_eq!(doc.shapes.len(), 1);
    assert_eq!(doc.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, 12.0, 23.0]);
    assert_eq!(doc.shapes[0].segments[0], Segment::Move(pt(12.0, 23.0)));
}

#[test]
fn adr0200_i4_use_transform_applies_before_its_offset() {
    let doc = ok(
        r##"<svg viewBox="0 0 10 10"><defs><rect id="r" width="1" height="1" fill="red"/></defs><g fill="blue"><use href="#r" transform="scale(2)" x="1" y="1"/></g></svg>"##,
    );
    assert_eq!(doc.shapes[0].transform, [2.0, 0.0, 0.0, 2.0, 2.0, 2.0]);
    assert_eq!(doc.shapes[0].fill, Paint::Solid([255, 0, 0]));
}

#[test]
fn adr0200_i4_referenced_content_inherits_from_the_use() {
    let doc = ok(
        r##"<svg viewBox="0 0 10 10"><defs fill="green"><rect id="r" width="1" height="1"/></defs><use href="#r" fill="red" fill-opacity="0.5" fill-rule="evenodd"/></svg>"##,
    );
    let s = &doc.shapes[0];
    assert_eq!(s.fill, Paint::Solid([255, 0, 0]));
    assert_eq!(s.fill_opacity, 0.5);
    assert_eq!(s.fill_rule, FillRule::EvenOdd);
}

#[test]
fn adr0200_i4_use_finds_elements_inside_glyph_groups() {
    let doc = ok(
        r##"<svg viewBox="0 0 10 10"><g id="glyph1"><rect id="r" width="1" height="1"/></g><use href="#r" x="5"/></svg>"##,
    );
    assert_eq!(doc.shapes.len(), 2);
    assert_eq!(doc.shapes[0].transform, IDENTITY);
    assert_eq!(doc.shapes[1].transform, [1.0, 0.0, 0.0, 1.0, 5.0, 0.0]);
}

#[test]
fn adr0200_i4_xlink_href_refers_like_href() {
    let doc = ok(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xl="http://www.w3.org/1999/xlink" viewBox="0 0 10 10"><defs><rect id="r" width="1" height="1"/></defs><use xl:href="#r" y="4"/></svg>"##,
    );
    assert_eq!(doc.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, 0.0, 4.0]);
}

// I5

#[test]
fn adr0200_i5_an_empty_input_is_malformed() {
    let e = err("");
    assert_eq!(e.kind, ErrorKind::Malformed);
    assert_eq!(e.element, "");
    assert_eq!(e.offset, 0);
    assert_eq!(err("<svg").kind, ErrorKind::Malformed);
    assert_eq!(
        parse(b"<svg viewBox=\"0 0 1 1\">\xff</svg>")
            .unwrap_err()
            .kind,
        ErrorKind::Malformed
    );
}

#[test]
fn adr0200_i5_a_document_without_shapes_is_ok() {
    let doc = ok(r#"<svg viewBox="0 0 10 10"/>"#);
    assert!(doc.shapes.is_empty());
    assert_eq!(
        doc.view_box,
        ViewBox {
            min_x: 0.0,
            min_y: 0.0,
            width: 10.0,
            height: 10.0
        }
    );
    let doc = ok(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1.5,2 3e1 .5"></svg>"#);
    assert_eq!(
        doc.view_box,
        ViewBox {
            min_x: -1.5,
            min_y: 2.0,
            width: 30.0,
            height: 0.5
        }
    );
}

#[test]
fn adr0200_i5_the_root_needs_a_positive_view_box() {
    check_error(
        &err("<svg/>"),
        ErrorKind::MissingAttribute,
        "svg",
        Some("viewBox"),
    );
    for value in [
        "0 0 0 10",
        "0 0 10 -1",
        "0 0 10",
        "0 0 10 10 1",
        "0 0 10px 10",
    ] {
        check_error(
            &err(&format!(r#"<svg viewBox="{value}"/>"#)),
            ErrorKind::InvalidValue,
            "svg",
            Some("viewBox"),
        );
    }
}

#[test]
fn adr0200_i5_the_root_must_be_an_svg_element() {
    assert_eq!(err(r#"<g viewBox="0 0 1 1"/>"#).kind, ErrorKind::Malformed);
    assert_eq!(
        err(r#"<svg xmlns="http://example.com/" viewBox="0 0 1 1"/>"#).kind,
        ErrorKind::Malformed
    );
    assert_eq!(
        err(r#"<!DOCTYPE svg><svg viewBox="0 0 1 1"/>"#).kind,
        ErrorKind::Malformed
    );
    // An undeclared prefix.
    assert_eq!(
        err(r#"<svg viewBox="0 0 1 1"><x:g/></svg>"#).kind,
        ErrorKind::Malformed
    );
}

#[test]
fn adr0200_i5_adr0201_i9_use_cycles_are_errors() {
    for svg in [
        r##"<svg viewBox="0 0 1 1"><g id="a"><use href="#a"/></g></svg>"##,
        r##"<svg viewBox="0 0 1 1"><defs><use id="u1" href="#u2"/><use id="u2" href="#u1"/></defs></svg>"##,
        r##"<svg viewBox="0 0 1 1"><use id="u" href="#u"/></svg>"##,
    ] {
        let e = err(svg);
        assert_eq!(e.kind, ErrorKind::CircularReference, "{svg}");
        assert_eq!(e.element, "use", "{svg}");
        assert_eq!(e.offset, svg.find("<use").unwrap(), "{svg}");
    }
}

fn use_chain(n: usize) -> String {
    let mut svg = String::from(r#"<svg viewBox="0 0 1 1"><defs><path id="u0" d="M0 0"/>"#);
    for i in 1..n {
        svg.push_str(&format!(r##"<use id="u{i}" href="#u{}"/>"##, i - 1));
    }
    svg.push_str(&format!(r##"</defs><use href="#u{}"/></svg>"##, n - 1));
    svg
}

#[test]
fn adr0200_i5_i10_use_expansion_deeper_than_64_is_too_complex() {
    assert_eq!(ok(&use_chain(64)).shapes.len(), 1);
    let svg = use_chain(65);
    let e = err(&svg);
    assert_eq!(e.kind, ErrorKind::TooComplex);
    assert_eq!(e.element, "use");
}

#[test]
fn adr0200_i5_i10_use_expansion_beyond_the_budget_is_too_complex() {
    let mut svg = String::from(
        r##"<svg viewBox="0 0 1 1"><use href="#n20"/><defs><rect id="n0" width="1" height="1"/>"##,
    );
    for i in 1..=20 {
        svg.push_str(&format!(
            r##"<g id="n{i}"><use href="#n{}"/><use href="#n{}"/></g>"##,
            i - 1,
            i - 1
        ));
    }
    svg.push_str("</defs></svg>");
    let e = err(&svg);
    assert_eq!(e.kind, ErrorKind::TooComplex);
    assert_eq!(e.element, "use");
}

#[test]
fn adr0200_i5_missing_references_name_the_attribute() {
    check_error(
        &err(r##"<svg viewBox="0 0 1 1"><use href="#nothing"/></svg>"##),
        ErrorKind::MissingReference,
        "use",
        Some("href"),
    );
    check_error(
        &err(r##"<svg viewBox="0 0 1 1"><use href="other.svg#r"/><rect id="r"/></svg>"##),
        ErrorKind::MissingReference,
        "use",
        Some("href"),
    );
    check_error(
        &err(r##"<svg viewBox="0 0 1 1"><rect fill="url(#nothing)"/></svg>"##),
        ErrorKind::MissingReference,
        "rect",
        Some("fill"),
    );
    // A gradient is not a use target, and a shape is not a paint.
    check_error(
        &err(r##"<svg viewBox="0 0 1 1"><linearGradient id="g"/><use href="#g"/></svg>"##),
        ErrorKind::MissingReference,
        "use",
        Some("href"),
    );
    check_error(
        &err(r##"<svg viewBox="0 0 1 1"><rect id="r" fill="url(#r)"/></svg>"##),
        ErrorKind::MissingReference,
        "rect",
        Some("fill"),
    );
    // IDs inside display="none" cannot be referenced.
    check_error(
        &err(
            r##"<svg viewBox="0 0 1 1"><g display="none"><rect id="r"/></g><use href="#r"/></svg>"##,
        ),
        ErrorKind::MissingReference,
        "use",
        Some("href"),
    );
    check_error(
        &err(r#"<svg viewBox="0 0 1 1"><use/></svg>"#),
        ErrorKind::MissingAttribute,
        "use",
        Some("href"),
    );
}

#[test]
fn adr0200_i5_unsupported_elements_are_named() {
    for name in [
        "text",
        "clipPath",
        "style",
        "svg",
        "a",
        "image",
        "mask",
        "pattern",
        "filter",
        "line",
        "symbol",
        "switch",
        "foreignObject",
    ] {
        check_error(
            &err(&format!(r#"<svg viewBox="0 0 1 1"><{name}/></svg>"#)),
            ErrorKind::UnsupportedElement,
            name,
            None,
        );
    }
    check_error(
        &err(r#"<svg xmlns:s="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><s:text/></svg>"#),
        ErrorKind::UnsupportedElement,
        "s:text",
        None,
    );
    // A stop outside a gradient, and other elements inside one.
    check_error(
        &err(r#"<svg viewBox="0 0 1 1"><stop/></svg>"#),
        ErrorKind::UnsupportedElement,
        "stop",
        None,
    );
    check_error(
        &err(r#"<svg viewBox="0 0 1 1"><linearGradient><rect/></linearGradient></svg>"#),
        ErrorKind::UnsupportedElement,
        "rect",
        None,
    );
}

#[test]
fn adr0200_i5_values_outside_the_accepted_range_are_named() {
    for (attr, value) in [
        ("opacity", "0.5"),
        ("stroke", "red"),
        ("display", "block"),
        ("fill-opacity", "1.5"),
        ("fill-opacity", "-0.1"),
        ("fill-rule", "inherit"),
        ("fill", "inherit"),
        ("fill", "#12345"),
        ("fill", "rgb(256, 0, 0)"),
        ("fill", "rgb(10%, 0%, 101%)"),
        ("fill", "rgb(10%, 0, 0)"),
        ("fill", "notacolor"),
        ("fill", "url(#g) red"),
        ("transform", "rotate(1 2)"),
        ("transform", "scale(1e400)"),
    ] {
        check_error(
            &err(&format!(
                r#"<svg viewBox="0 0 1 1"><rect {attr}="{value}"/></svg>"#
            )),
            ErrorKind::InvalidValue,
            "rect",
            Some(attr),
        );
    }
    for (element, attr, value) in [
        ("rect", "x", "50%"),
        ("rect", "width", "10px"),
        ("rect", "width", "-1"),
        ("rect", "rx", "-1"),
        ("circle", "r", "-1"),
        ("ellipse", "ry", "-1"),
        ("polygon", "points", "1 2 3"),
        ("polygon", "points", ""),
        ("polyline", "points", "1 2 3 x"),
        ("path", "d", "L1 2"),
        ("path", "d", "M0 0 L1e400 0"),
        ("path", "d", "M0 0 &#x4c; 1 1"),
        ("use", "x", "1em"),
    ] {
        let target = if element == "use" {
            r##" href="#p"/><path id="p" d="M0 0""##
        } else {
            ""
        };
        check_error(
            &err(&format!(
                r#"<svg viewBox="0 0 1 1"><{element} {attr}="{value}"{target}/></svg>"#
            )),
            ErrorKind::InvalidValue,
            element,
            Some(attr),
        );
    }
}

#[test]
fn adr0200_i5_unsupported_attributes_are_named() {
    for (body, element, attr) in [
        (
            r#"<linearGradient href="other"/>"#,
            "linearGradient",
            "href",
        ),
        (
            r#"<linearGradient xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="other"/>"#,
            "linearGradient",
            "xlink:href",
        ),
        (r#"<radialGradient fr="0.1"/>"#, "radialGradient", "fr"),
        (r#"<rect color="red"/>"#, "rect", "color"),
        (r#"<rect style="color: red"/>"#, "rect", "color"),
        (r#"<use width="1" href="x"/>"#, "use", "width"),
        (r#"<g x="1"/>"#, "g", "x"),
        (r#"<rect cx="1"/>"#, "rect", "cx"),
    ] {
        check_error(
            &err(&format!(r#"<svg viewBox="0 0 1 1">{body}</svg>"#)),
            ErrorKind::UnsupportedAttribute,
            element,
            Some(attr),
        );
    }
    check_error(
        &err(r#"<svg viewBox="0 0 1 1" transform="scale(2)"/>"#),
        ErrorKind::UnsupportedAttribute,
        "svg",
        Some("transform"),
    );
}

#[test]
fn adr0200_i5_fill_rule_evenodd_is_returned() {
    let s = shape(r#"<rect width="1" height="1" fill-rule="evenodd"/>"#);
    assert_eq!(s.fill_rule, FillRule::EvenOdd);
    let s = shape(
        r#"<g style="fill-rule: evenodd"><rect width="1" height="1" fill-rule="nonzero"/></g>"#,
    );
    assert_eq!(s.fill_rule, FillRule::NonZero);
}

#[test]
fn adr0200_i5_fill_none_shapes_are_returned() {
    let s = shape(r#"<rect width="1" height="1" fill="none"/>"#);
    assert_eq!(s.fill, Paint::None);
}

#[test]
fn adr0200_i5_unwritten_fill_is_opaque_black_nonzero() {
    let s = shape(r#"<rect width="1" height="1"/>"#);
    assert_eq!(s.fill, Paint::Solid([0, 0, 0]));
    assert_eq!(s.fill_opacity, 1.0);
    assert_eq!(s.fill_rule, FillRule::NonZero);
    assert_eq!(s.element, ElementKind::Rect);
}

#[test]
fn adr0200_i5_fill_colors() {
    for (value, want) in [
        ("#f80", Paint::Solid([0xff, 0x88, 0x00])),
        ("#FF8000", Paint::Solid([0xff, 0x80, 0x00])),
        ("rgb(1, 2, 255)", Paint::Solid([1, 2, 255])),
        ("rgb( 0%,50%,100% )", Paint::Solid([0, 128, 255])),
        ("rgb(10%, 0.1%, 99.9%)", Paint::Solid([26, 0, 255])),
        ("cornflowerblue", Paint::Solid([100, 149, 237])),
        ("yellowgreen", Paint::Solid([154, 205, 50])),
        ("aliceblue", Paint::Solid([240, 248, 255])),
        ("currentColor", Paint::CurrentColor),
        ("none", Paint::None),
    ] {
        let s = shape(&format!(r#"<rect fill="{value}"/>"#));
        assert_eq!(s.fill, want, "{value}");
    }
    let s = shape(r#"<rect style="fill: red ; fill-opacity:0.25" fill="blue" fill-opacity="1"/>"#);
    assert_eq!(s.fill, Paint::Solid([255, 0, 0]));
    assert_eq!(s.fill_opacity, 0.25);
    let s = shape(r#"<rect style="fill:red;fill:lime"/>"#);
    assert_eq!(s.fill, Paint::Solid([0, 255, 0]));
}

#[test]
fn adr0200_i5_style_declarations() {
    for (style, attr) in [("fill", "style"), ("fill: red; fill-opacity", "style")] {
        check_error(
            &err(&format!(
                r#"<svg viewBox="0 0 1 1"><rect style="{style}"/></svg>"#
            )),
            ErrorKind::InvalidValue,
            "rect",
            Some(attr),
        );
    }
    // Declarations of ignored stroke- properties are allowed.
    let s = shape(r#"<rect style="stroke:none;stroke-width:2;;"/>"#);
    assert_eq!(s.fill, Paint::Solid([0, 0, 0]));
}

#[test]
fn adr0200_i5_missing_geometry_attributes() {
    check_error(
        &err(r#"<svg viewBox="0 0 1 1"><path/></svg>"#),
        ErrorKind::MissingAttribute,
        "path",
        Some("d"),
    );
    for name in ["polygon", "polyline"] {
        check_error(
            &err(&format!(r#"<svg viewBox="0 0 1 1"><{name}/></svg>"#)),
            ErrorKind::MissingAttribute,
            name,
            Some("points"),
        );
    }
}

#[test]
fn adr0200_i5_an_empty_d_is_a_shape_without_segments() {
    for d in ["", "  \n "] {
        let s = shape(&format!(r#"<path d="{d}"/>"#));
        assert!(s.segments.is_empty());
        assert_eq!(s.bounds, None);
    }
}

#[test]
fn adr0200_i5_degenerate_shapes_are_returned() {
    let s = shape(r#"<rect x="1" y="2" height="3"/>"#);
    assert_eq!(
        s.segments,
        [
            Segment::Move(pt(1.0, 2.0)),
            Segment::Line(pt(1.0, 2.0)),
            Segment::Line(pt(1.0, 5.0)),
            Segment::Line(pt(1.0, 5.0)),
            Segment::Close,
        ]
    );
    let s = shape(r#"<rect width="0" height="3" rx="1"/>"#);
    assert_eq!(s.segments.len(), 5);
    let s = shape(r#"<circle cx="1" cy="1" r="0"/>"#);
    assert_eq!(s.element, ElementKind::Circle);
    assert!(
        points(&s.segments).iter().all(|p| *p == pt(1.0, 1.0)),
        "{:?}",
        s.segments
    );
    assert_eq!(
        s.bounds,
        Some(Bounds {
            min: pt(1.0, 1.0),
            max: pt(1.0, 1.0)
        })
    );
}

#[test]
fn adr0200_i5_the_first_error_in_document_order_wins() {
    // The use comes first, but the error is in the referenced element.
    let svg =
        r##"<svg viewBox="0 0 1 1"><use href="#p"/><path id="p" d="M0 0" opacity="0.5"/></svg>"##;
    let e = err(svg);
    check_error(&e, ErrorKind::InvalidValue, "path", Some("opacity"));
    assert_eq!(e.offset, svg.find("<path").unwrap());
    // An attribute error before an element error of the same element, and
    // the first written attribute first.
    let svg = r#"<svg viewBox="0 0 1 1"><path stroke="red" opacity="0.5"/></svg>"#;
    check_error(&err(svg), ErrorKind::InvalidValue, "path", Some("stroke"));
    // A later element's error does not hide an earlier one.
    let svg = r#"<svg viewBox="0 0 1 1"><text/><rect fill="bad"/></svg>"#;
    let e = err(svg);
    check_error(&e, ErrorKind::UnsupportedElement, "text", None);
    assert_eq!(e.offset, svg.find("<text").unwrap());
}

#[test]
fn adr0200_i5_attribute_lexical_errors_are_malformed() {
    for svg in [
        r#"<svg viewBox="0 0 1 1"><rect width=1/></svg>"#,
        r#"<svg viewBox="0 0 1 1"><rect hidden/></svg>"#,
        r#"<svg viewBox="0 0 1 1"><rect x="1" x="2"/></svg>"#,
        r#"<svg viewBox="0 0 1 1"><rect id="a"/><rect id="a"/></svg>"#,
    ] {
        assert_eq!(err(svg).kind, ErrorKind::Malformed, "{svg}");
    }
}

// I6

fn same_result(base: &str, variant: &str) {
    assert_eq!(ok(variant), ok(base), "{variant}");
}

#[test]
fn adr0200_i6_ignored_root_attributes_do_not_change_the_result() {
    let base = r#"<svg viewBox="0 0 10 10"><rect width="1" height="1"/></svg>"#;
    same_result(
        base,
        r#"<svg version="1.1" width="210mm" height="50%" x="bad" y="1" preserveAspectRatio="none" viewBox="0 0 10 10" xml:space="preserve" class="c" data-x="1"><rect width="1" height="1" id="r" class="c" data-name="&amp;"/></svg>"#,
    );
}

#[test]
fn adr0200_i6_hidden_subtrees_are_skipped_but_lexed() {
    let base = r#"<svg viewBox="0 0 10 10"><rect width="1" height="1"/></svg>"#;
    same_result(
        base,
        r#"<svg viewBox="0 0 10 10"><g display="none"><text>x</text><rect fill="bad"/></g><rect width="1" height="1"/></svg>"#,
    );
    same_result(
        base,
        r#"<svg viewBox="0 0 10 10"><text style="display:none"/><rect width="1" height="1"/></svg>"#,
    );
    assert_eq!(
        err(r#"<svg viewBox="0 0 10 10"><g display="none"><rect width=1/></g></svg>"#).kind,
        ErrorKind::Malformed
    );
    assert_eq!(
        err(r#"<svg viewBox="0 0 10 10"><g display="none"><rect id="a"/></g><rect id="a"/></svg>"#)
            .kind,
        ErrorKind::Malformed
    );
    assert_eq!(
        err(r#"<svg viewBox="0 0 10 10"><g display="none"><q:rect/></g></svg>"#).kind,
        ErrorKind::Malformed
    );
}

#[test]
fn adr0200_i6_foreign_namespaces_do_not_change_the_result() {
    let base = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><g><rect width="1" height="1"/></g></svg>"#;
    same_result(
        base,
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd" viewBox="0 0 10 10" inkscape:version="1.3"><sodipodi:namedview pagecolor="#fff"><inkscape:page x="0"/><text/></sodipodi:namedview><g inkscape:label="Layer 1" inkscape:groupmode="layer"><rect width="1" height="1" sodipodi:nodetypes="cc"/></g></svg>"##,
    );
    // An element of the default namespace redeclared to another one.
    same_result(
        base,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><g><rect width="1" height="1"/><x xmlns="http://example.com/"><text/></x></g></svg>"#,
    );
}

#[test]
fn adr0200_i6_title_desc_and_metadata_do_not_change_the_result() {
    let base = r#"<svg viewBox="0 0 10 10"><rect width="1" height="1"/></svg>"#;
    same_result(
        base,
        r#"<svg viewBox="0 0 10 10"><title>A <text/> title</title><desc><image/></desc><metadata><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/><clipPath/></metadata><rect width="1" height="1"><title>t</title></rect></svg>"#,
    );
}

// I7

#[test]
fn adr0200_i7_linear_gradient_defaults() {
    let s = shape(
        r##"<linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient><rect width="1" height="1" fill="url(#g)"/>"##,
    );
    assert_eq!(
        s.fill,
        Paint::Linear(LinearGradient {
            x1: 0.0,
            y1: 0.0,
            x2: 1.0,
            y2: 0.0,
            units: Units::ObjectBoundingBox,
            transform: IDENTITY,
            spread: Spread::Pad,
            stops: vec![sofel_svg::file::GradientStop {
                offset: 0.0,
                color: StopColor::Rgb([255, 0, 0]),
                opacity: 1.0
            }],
        })
    );
}

#[test]
fn adr0200_i7_radial_gradient_defaults_and_user_space_percentages() {
    let doc = ok(
        r##"<svg viewBox="0 0 30 40"><defs><radialGradient id="a"/><radialGradient id="b" gradientUnits="userSpaceOnUse" r="50%" cx="10%" fy="25%" spreadMethod="reflect" gradientTransform="translate(1 2)"/><linearGradient id="c" gradientUnits="userSpaceOnUse" y2="10%"/></defs><rect fill="url(#a)"/><rect fill="url(#b)"/><rect fill="url(#c)"/></svg>"##,
    );
    let Paint::Radial(a) = &doc.shapes[0].fill else {
        panic!()
    };
    assert_eq!(
        *a,
        RadialGradient {
            cx: 0.5,
            cy: 0.5,
            r: 0.5,
            fx: 0.5,
            fy: 0.5,
            units: Units::ObjectBoundingBox,
            transform: IDENTITY,
            spread: Spread::Pad,
            stops: vec![],
        }
    );
    let Paint::Radial(b) = &doc.shapes[1].fill else {
        panic!()
    };
    assert_eq!(
        b.r.to_bits(),
        (0.5 * ((900.0f64 + 1600.0) / 2.0).sqrt()).to_bits()
    );
    assert_eq!(b.cx, 3.0);
    assert_eq!(b.cy, 20.0);
    assert_eq!(b.fx, 3.0);
    assert_eq!(b.fy, 10.0);
    assert_eq!(b.units, Units::UserSpaceOnUse);
    assert_eq!(b.spread, Spread::Reflect);
    assert_eq!(b.transform, [1.0, 0.0, 0.0, 1.0, 1.0, 2.0]);
    let Paint::Linear(c) = &doc.shapes[2].fill else {
        panic!()
    };
    assert_eq!((c.x1, c.y1, c.x2, c.y2), (0.0, 0.0, 30.0, 4.0));
}

#[test]
fn adr0200_i7_object_bounding_box_percentages_divide_by_100() {
    let s = shape(
        r##"<linearGradient id="g" x1="10%" y1="0.2" x2="150%" spreadMethod="repeat"/><rect fill="url(#g)"/>"##,
    );
    let Paint::Linear(g) = s.fill else { panic!() };
    assert_eq!((g.x1, g.y1, g.x2, g.y2), (0.1, 0.2, 1.5, 0.0));
    assert_eq!(g.spread, Spread::Repeat);
}

#[test]
fn adr0200_i7_stop_offsets_are_clamped_and_never_decrease() {
    let s = shape(
        r##"<linearGradient id="g"><stop offset="0.5"/><stop offset="20%" stop-color="currentColor" stop-opacity="0.5"/><stop offset="1.5" style="stop-color: #00f; stop-opacity: 0"/><stop offset="-1"/></linearGradient><rect fill="url(#g)"/>"##,
    );
    let Paint::Linear(g) = s.fill else { panic!() };
    let offsets: Vec<_> = g.stops.iter().map(|s| s.offset).collect();
    assert_eq!(offsets, [0.5, 0.5, 1.0, 1.0]);
    assert_eq!(g.stops[0].color, StopColor::Rgb([0, 0, 0]));
    assert_eq!(g.stops[1].color, StopColor::CurrentColor);
    assert_eq!(g.stops[1].opacity, 0.5);
    assert_eq!(g.stops[2].color, StopColor::Rgb([0, 0, 255]));
    assert_eq!(g.stops[2].opacity, 0.0);
    for (attr, value) in [
        ("stop-opacity", "2"),
        ("stop-color", "none"),
        ("stop-color", "url(#g)"),
        ("offset", "1px"),
    ] {
        check_error(
            &err(&format!(
                r#"<svg viewBox="0 0 1 1"><linearGradient><stop {attr}="{value}"/></linearGradient></svg>"#
            )),
            ErrorKind::InvalidValue,
            "stop",
            Some(attr),
        );
    }
}

#[test]
fn adr0200_i7_a_gradient_without_stops_has_empty_stops() {
    let s = shape(r##"<radialGradient id="g"></radialGradient><rect fill="url(#g)"/>"##);
    let Paint::Radial(g) = s.fill else { panic!() };
    assert!(g.stops.is_empty());
}

#[test]
fn adr0200_i7_gradients_are_copied_per_shape_and_inside_hidden_ancestors_are_missing() {
    let doc = ok(
        r##"<svg viewBox="0 0 1 1"><linearGradient id="g"><stop/></linearGradient><rect fill="url(#g)"/><rect fill="url(#g)" fill-opacity="0.5"/></svg>"##,
    );
    assert_eq!(doc.shapes[0].fill, doc.shapes[1].fill);
    assert_eq!(doc.shapes[1].fill_opacity, 0.5);
    check_error(
        &err(
            r##"<svg viewBox="0 0 1 1"><defs display="none"><linearGradient id="g"/></defs><rect fill="url(#g)"/></svg>"##,
        ),
        ErrorKind::MissingReference,
        "rect",
        Some("fill"),
    );
}

#[test]
fn adr0200_i7_bounds_include_curve_extrema() {
    let s = shape(r#"<path d="M0 0 C0 4 4 4 4 0 Q2 -4 0 0"/>"#);
    assert_eq!(
        s.bounds,
        Some(Bounds {
            min: pt(0.0, -2.0),
            max: pt(4.0, 3.0)
        })
    );
}

// Root ADR 0201 I3

#[test]
fn adr0201_i3_a_lexical_error_wins_over_an_earlier_element_error() {
    for svg in [
        r#"<svg viewBox="0 0 1 1"><rect fill="bad"/><g></svg>"#,
        r#"<svg viewBox="0 0 1 1"><rect fill="bad"/><path d="M0 0""#,
        r#"<svg viewBox="0 0 1 1"><rect fill="bad"/></svg><svg/>"#,
        r#"<svg viewBox="0 0 1 1"><rect fill="bad"/><!DOCTYPE x></svg>"#,
    ] {
        let e = err(svg);
        assert_eq!(e.kind, ErrorKind::Malformed, "{svg}");
        assert!(e.offset > svg.find("<rect").unwrap(), "{svg}: {e:?}");
    }
}

#[test]
fn adr0201_i3_a_duplicate_id_is_an_element_error() {
    let svg = r#"<svg viewBox="0 0 1 1"><rect id="a" fill="bad"/><g id="a"/></svg>"#;
    let e = err(svg);
    check_error(&e, ErrorKind::InvalidValue, "rect", Some("fill"));
    assert_eq!(e.offset, svg.find("<rect").unwrap());
    let svg = r#"<svg viewBox="0 0 1 1"><g id="a"/><rect id="a"/><rect fill="bad"/></svg>"#;
    let e = err(svg);
    assert_eq!(e.kind, ErrorKind::Malformed);
    assert_eq!(e.offset, svg.find("<rect").unwrap());
}

#[test]
fn adr0201_i3_a_root_that_is_not_svg_is_an_element_error() {
    // The element error at the root comes first by its offset, and a later
    // lexical error still wins over it.
    let e = err(r#"<g viewBox="0 0 1 1"><rect fill="bad"/></g>"#);
    assert_eq!(e.kind, ErrorKind::Malformed);
    assert_eq!(e.offset, 0);
    let e = err(r#"<g viewBox="0 0 1 1"><rect/>"#);
    assert_eq!(e.kind, ErrorKind::Malformed);
    assert_ne!(e.offset, 0, "{e:?}");
}

#[test]
fn adr0201_i3_without_lexical_errors_the_smaller_offset_wins() {
    let svg = r#"<svg viewBox="0 0 1 1"><rect stroke="red"/><rect fill="bad"/></svg>"#;
    let e = err(svg);
    check_error(&e, ErrorKind::InvalidValue, "rect", Some("stroke"));
    assert_eq!(e.offset, svg.find("<rect").unwrap());
}

// Root ADR 0201 I4

/// Groups without segments: `n0` is empty, each `n<i>` holds two uses of
/// `n<i-1>`, and `extra` uses of `n0` and `ones` uses of `m` (a group with
/// one child group) follow. Nothing is in `defs`, so every use is drawn.
/// Returns the document and its count of counted elements.
fn empty_groups(levels: usize, extra: usize, ones: usize) -> (String, usize) {
    let mut svg = String::from(r#"<svg viewBox="0 0 1 1"><g id="n0"/><g id="m"><g/></g>"#);
    // The counted elements of a use: itself, and the g, use and shape
    // elements of its target's subtree, with nested uses counted again.
    let mut subtree = 1; // n0
    let mut count = 0;
    for i in 1..=levels {
        svg.push_str(&format!(
            r##"<g id="n{i}"><use href="#n{0}"/><use href="#n{0}"/></g>"##,
            i - 1
        ));
        let use_count = 1 + subtree;
        count += 2 * use_count;
        subtree = 1 + 2 * use_count;
    }
    for _ in 0..extra {
        svg.push_str(r##"<use href="#n0"/>"##);
        count += 2;
    }
    for _ in 0..ones {
        svg.push_str(r##"<use href="#m"/>"##);
        count += 3;
    }
    svg.push_str("</svg>");
    (svg, count)
}

#[test]
fn adr0201_i4_counted_elements_beyond_the_budget_are_too_complex() {
    // The documents are shorter than 8,192 bytes: the budget is 65,536.
    let (svg, count) = empty_groups(13, 29, 1);
    assert!(svg.len() < 8192);
    assert_eq!(count, 65_537);
    let e = err(&svg);
    assert_eq!(e.kind, ErrorKind::TooComplex, "{e:?}");
}

#[test]
fn adr0201_i4_counted_elements_equal_to_the_budget_are_ok() {
    let (svg, count) = empty_groups(13, 30, 0);
    assert!(svg.len() < 8192);
    assert_eq!(count, 65_536);
    assert!(ok(&svg).shapes.is_empty());
}

// Root ADR 0201 I5

#[test]
fn adr0201_i5_svg_children_of_shapes_use_and_stop_are_unsupported() {
    for (body, name) in [
        (r#"<path d="M0 0"><rect/></path>"#, "rect"),
        (
            r##"<path id="a" d="M0 0"/><use href="#a"><circle/></use>"##,
            "circle",
        ),
        (r#"<linearGradient><stop><g/></stop></linearGradient>"#, "g"),
    ] {
        check_error(
            &err(&format!(r#"<svg viewBox="0 0 1 1">{body}</svg>"#)),
            ErrorKind::UnsupportedElement,
            name,
            None,
        );
    }
}

#[test]
fn adr0201_i5_title_inside_a_shape_and_hidden_shapes_are_ok() {
    assert_eq!(
        ok(r#"<svg viewBox="0 0 1 1"><path d="M0 0"><title>t</title></path></svg>"#)
            .shapes
            .len(),
        1
    );
    assert!(
        ok(r#"<svg viewBox="0 0 1 1"><path display="none" d="M0 0"><rect/></path></svg>"#)
            .shapes
            .is_empty()
    );
}

// Root ADR 0201 I6

#[test]
fn adr0201_i6_ids_inside_skipped_subtrees_cannot_be_referenced() {
    check_error(
        &err(
            r##"<svg xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd" viewBox="0 0 1 1"><sodipodi:namedview><rect id="g1" width="1" height="1"/></sodipodi:namedview><use href="#g1"/></svg>"##,
        ),
        ErrorKind::MissingReference,
        "use",
        Some("href"),
    );
    check_error(
        &err(
            r##"<svg viewBox="0 0 1 1"><title><linearGradient id="g1"/></title><rect fill="url(#g1)"/></svg>"##,
        ),
        ErrorKind::MissingReference,
        "rect",
        Some("fill"),
    );
}

#[test]
fn adr0201_i6_references_inside_skipped_subtrees_are_not_checked() {
    assert!(
        ok(
            r##"<svg viewBox="0 0 1 1"><g display="none"><use href="#g1"/></g><title><g id="g1"/></title></svg>"##
        )
        .shapes
        .is_empty()
    );
}

// Root ADR 0201 I7

#[test]
fn adr0201_i7_css_comments_name_style_and_important_names_the_declaration() {
    for (style, attr) in [
        ("fill: red /* c */", "style"),
        ("/* c */ fill: red", "style"),
        ("fill: red !important", "fill"),
    ] {
        check_error(
            &err(&format!(
                r#"<svg viewBox="0 0 1 1"><rect style="{style}"/></svg>"#
            )),
            ErrorKind::InvalidValue,
            "rect",
            Some(attr),
        );
    }
}

// Root ADR 0201 I8

#[test]
fn adr0201_i8_user_space_percentages_are_p_over_100_times_ref() {
    let doc = ok(
        r##"<svg viewBox="0 0 30 40"><radialGradient id="r" gradientUnits="userSpaceOnUse" r="50%"/><rect fill="url(#r)"/></svg>"##,
    );
    let Paint::Radial(g) = &doc.shapes[0].fill else {
        panic!()
    };
    assert_eq!(
        g.r.to_bits(),
        ((50.0f64 / 100.0) * ((900.0f64 + 1600.0) / 2.0).sqrt()).to_bits()
    );
    let doc = ok(
        r##"<svg viewBox="0 0 7 1"><linearGradient id="l" gradientUnits="userSpaceOnUse" x1="33%"/><rect fill="url(#l)"/></svg>"##,
    );
    let Paint::Linear(g) = &doc.shapes[0].fill else {
        panic!()
    };
    assert_eq!(g.x1.to_bits(), ((33.0f64 / 100.0) * 7.0).to_bits());
}

// Root ADR 0201 I9

#[test]
fn adr0201_i9_a_cycle_names_its_first_use() {
    for (svg, first) in [
        (
            r##"<svg viewBox="0 0 1 1"><use id="a" href="#b"/><use id="b" href="#a"/></svg>"##,
            r#"<use id="a""#,
        ),
        // A use outside the cycle comes first but is not named.
        (
            r##"<svg viewBox="0 0 1 1"><use id="x" href="#b"/><use id="a" href="#b"/><use id="b" href="#a"/></svg>"##,
            r#"<use id="a""#,
        ),
        (
            r##"<svg viewBox="0 0 1 1"><defs><use id="a" href="#b"/><use id="b" href="#a"/></defs></svg>"##,
            r#"<use id="a""#,
        ),
    ] {
        let e = err(svg);
        check_error(&e, ErrorKind::CircularReference, "use", None);
        assert_eq!(e.offset, svg.find(first).unwrap(), "{svg}");
    }
}

#[test]
fn adr0201_i9_cycles_inside_hidden_subtrees_are_ok() {
    assert!(
        ok(
            r##"<svg viewBox="0 0 1 1"><g display="none"><use id="a" href="#b"/><use id="b" href="#a"/></g></svg>"##
        )
        .shapes
        .is_empty()
    );
}

// I10

#[test]
fn adr0200_i10_prefixes_and_changed_bytes_of_a_document_stop() {
    // Every 13th prefix and every 17th byte keep the debug build fast.
    let data: &[u8] = include_bytes!("data/adr0200-ktav-accepted.svg");
    for end in (0..=data.len()).step_by(13) {
        let _ = parse(&data[..end]);
    }
    for i in (0..data.len()).step_by(17) {
        let mut changed = data.to_vec();
        changed[i] ^= 0x20;
        let _ = parse(&changed);
    }
}

#[test]
fn adr0201_i9_a_cycle_before_an_attribute_error_wins() {
    let svg =
        r##"<svg viewBox="0 0 1 1"><use id="a" href="#b"/><use id="b" href="#a" x="bad"/></svg>"##;
    let e = err(svg);
    check_error(&e, ErrorKind::CircularReference, "use", None);
    assert_eq!(e.offset, svg.find("<use").unwrap());
}
