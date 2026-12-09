#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    clippy::arithmetic_side_effects,
    clippy::panic
)]
//! The rows of the tables of ktav ADR 0045 ("SVG の読み方", "`fill` の
//!値", "色の勾配") through `sofel_svg::file::parse` (root ADR 0200 A1,
//! A2).
use sofel_svg::file::{
    ElementKind, ErrorKind, FillRule, GradientStop, Paint, Spread, StopColor, Units, ViewBox, parse,
};

const ACCEPTED: &[u8] = include_bytes!("data/adr0200-ktav-accepted.svg");

#[test]
fn adr0200_a1_every_accepted_row_is_read() {
    let doc = parse(ACCEPTED).unwrap();
    assert_eq!(
        doc.view_box,
        ViewBox {
            min_x: 0.0,
            min_y: 0.0,
            width: 100.0,
            height: 100.0
        }
    );
    let kinds: Vec<_> = doc.shapes.iter().map(|s| s.element).collect();
    assert_eq!(
        kinds,
        [
            ElementKind::Path,
            ElementKind::Rect,
            ElementKind::Circle,
            ElementKind::Ellipse,
            ElementKind::Polygon,
            ElementKind::Polyline,
            ElementKind::Rect,
            ElementKind::Circle,
            ElementKind::Path,
            ElementKind::Ellipse,
            ElementKind::Path,
            ElementKind::Path,
        ]
    );
    let fills: Vec<_> = doc.shapes.iter().map(|s| s.fill.clone()).collect();
    assert_eq!(fills[0], Paint::Solid([0xaa, 0xbb, 0xcc]));
    assert_eq!(fills[1], Paint::Solid([0xa0, 0xb0, 0xc0]));
    assert_eq!(fills[2], Paint::Solid([1, 2, 3]));
    assert_eq!(fills[3], Paint::Solid([255, 0, 128]));
    assert_eq!(fills[4], Paint::Solid([0, 128, 128]));
    assert_eq!(fills[5], Paint::CurrentColor);
    assert_eq!(fills[8], Paint::None);
    assert_eq!(fills[10], Paint::Solid([0, 0, 0]));
    let opacities: Vec<_> = doc.shapes.iter().map(|s| s.fill_opacity).collect();
    assert_eq!(
        opacities,
        [1.0, 0.5, 1.0, 1.0, 1.0, 1.0, 1.0, 0.25, 1.0, 1.0, 1.0, 1.0]
    );
    let rules: Vec<_> = doc.shapes.iter().map(|s| s.fill_rule).collect();
    assert_eq!(rules[8], FillRule::EvenOdd);
    assert!(
        rules
            .iter()
            .enumerate()
            .all(|(i, r)| i == 8 || *r == FillRule::NonZero)
    );
    for s in &doc.shapes[..10] {
        assert_eq!(s.transform, [1.0, 0.0, 0.0, 1.0, 1.0, 2.0]);
    }
    assert_eq!(doc.shapes[10].transform, [2.0, 0.0, 0.0, 2.0, 10.0, 12.0]);

    let Paint::Linear(lin) = &fills[6] else {
        panic!("{:?}", fills[6])
    };
    assert_eq!((lin.x1, lin.y1, lin.x2, lin.y2), (0.0, 0.1, 1.0, 0.9));
    assert_eq!(lin.units, Units::ObjectBoundingBox);
    assert_eq!(lin.spread, Spread::Reflect);
    let (sin, cos) = sofel_geom::sin_cos_f64(45f64.to_radians());
    assert_eq!(lin.transform[..4], [cos, sin, -sin, cos]);
    assert_eq!(
        lin.stops,
        [
            GradientStop {
                offset: 0.0,
                color: StopColor::Rgb([255, 0, 0]),
                opacity: 1.0
            },
            GradientStop {
                offset: 0.5,
                color: StopColor::Rgb([0, 255, 0]),
                opacity: 0.5
            },
            GradientStop {
                offset: 1.0,
                color: StopColor::CurrentColor,
                opacity: 1.0
            },
        ]
    );
    let Paint::Radial(rad) = &fills[7] else {
        panic!("{:?}", fills[7])
    };
    assert_eq!(
        (rad.cx, rad.cy, rad.r, rad.fx, rad.fy),
        (50.0, 50.0, 40.0, 40.0, 45.0)
    );
    assert_eq!(rad.units, Units::UserSpaceOnUse);
    assert_eq!(rad.spread, Spread::Pad);
    assert_eq!(rad.transform, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(
        rad.stops,
        [
            GradientStop {
                offset: 0.0,
                color: StopColor::Rgb([0, 0, 255]),
                opacity: 1.0
            },
            GradientStop {
                offset: 1.0,
                color: StopColor::Rgb([255, 128, 0]),
                opacity: 0.0
            },
        ]
    );
    let Paint::Radial(rad2) = &fills[9] else {
        panic!("{:?}", fills[9])
    };
    assert_eq!(rad2.spread, Spread::Repeat);
    assert!(rad2.stops.is_empty());
}

fn check(body: &str, kind: ErrorKind, element: &str, attribute: Option<&str>) {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10">{body}</svg>"#
    );
    let e = parse(svg.as_bytes()).unwrap_err();
    assert_eq!(e.kind, kind, "{body}: {e:?}");
    assert_eq!(e.element, element, "{body}: {e:?}");
    assert_eq!(e.attribute.as_deref(), attribute, "{body}: {e:?}");
}

#[test]
fn adr0200_a2_elements_outside_the_tables_are_named() {
    for name in [
        "style",
        "svg",
        "a",
        "text",
        "image",
        "clipPath",
        "mask",
        "pattern",
        "filter",
        "line",
        "symbol",
        "switch",
        "foreignObject",
        "marker",
        "tspan",
    ] {
        check(
            &format!("<{name}/>"),
            ErrorKind::UnsupportedElement,
            name,
            None,
        );
    }
    check(
        "<xlink:thing/>",
        ErrorKind::UnsupportedElement,
        "xlink:thing",
        None,
    );
}

#[test]
fn adr0200_a2_attributes_outside_the_tables_are_named() {
    for (body, element, attribute) in [
        (r##"<rect xlink:href="#a"/>"##, "rect", "xlink:href"),
        (r##"<g href="#a"/>"##, "g", "href"),
        (
            r##"<use xlink:href="#p" xlink:title="t"/><path id="p" d="M0 0"/>"##,
            "use",
            "xlink:title",
        ),
        (r##"<linearGradient href="#b"/>"##, "linearGradient", "href"),
        (
            r##"<radialGradient xlink:href="#b"/>"##,
            "radialGradient",
            "xlink:href",
        ),
        (r#"<radialGradient fr="0"/>"#, "radialGradient", "fr"),
        (r#"<rect clip-path="none"/>"#, "rect", "clip-path"),
        (
            r#"<rect stroke-width="1" stroke="none" mask="x"/>"#,
            "rect",
            "mask",
        ),
        (r#"<path d="M0 0" xml:lang="en"/>"#, "path", "xml:lang"),
        (r#"<g style="font-size: 2"/>"#, "g", "font-size"),
        (r#"<g style="stop-color: red"/>"#, "g", "stop-color"),
        (r#"<g stop-color="red"/>"#, "g", "stop-color"),
        (r#"<rect width="1" height="1" x1="2"/>"#, "rect", "x1"),
    ] {
        check(
            body,
            ErrorKind::UnsupportedAttribute,
            element,
            Some(attribute),
        );
    }
    let e = parse(br#"<svg viewBox="0 0 1 1" transform="scale(2)"/>"#).unwrap_err();
    assert_eq!(e.kind, ErrorKind::UnsupportedAttribute);
    assert_eq!(e.attribute.as_deref(), Some("transform"));
}

#[test]
fn adr0200_a2_values_outside_the_tables_are_named() {
    for (attribute, value) in [
        ("fill-rule", "even-odd"),
        ("stroke", "black"),
        ("stroke", "url(#a)"),
        ("opacity", "0.99"),
        ("display", "block"),
        ("display", "inherit"),
        ("fill-opacity", "2"),
        ("fill-opacity", "50%"),
        ("fill", "inherit"),
        ("fill", "context-fill"),
        ("fill", "transparent"),
        ("fill", "#ggg"),
        ("transform", "translate(1 2"),
    ] {
        check(
            &format!(r#"<rect {attribute}="{value}"/>"#),
            ErrorKind::InvalidValue,
            "rect",
            Some(attribute),
        );
    }
    for (body, element, attribute) in [
        (
            r#"<linearGradient gradientUnits="strokeWidth"/>"#,
            "linearGradient",
            "gradientUnits",
        ),
        (
            r#"<linearGradient spreadMethod="mirror"/>"#,
            "linearGradient",
            "spreadMethod",
        ),
        (
            r#"<linearGradient gradientTransform="spin(1)"/>"#,
            "linearGradient",
            "gradientTransform",
        ),
        (r#"<radialGradient r="-1"/>"#, "radialGradient", "r"),
        (
            r#"<linearGradient><stop stop-opacity="-1"/></linearGradient>"#,
            "stop",
            "stop-opacity",
        ),
        (
            r#"<linearGradient><stop stop-color="inherit"/></linearGradient>"#,
            "stop",
            "stop-color",
        ),
    ] {
        check(body, ErrorKind::InvalidValue, element, Some(attribute));
    }
    let e = parse(br#"<svg viewBox="0 0 -1 1"/>"#).unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidValue);
    let e = parse(br#"<svg width="1" height="1"/>"#).unwrap_err();
    assert_eq!(e.kind, ErrorKind::MissingAttribute);
    assert_eq!(e.attribute.as_deref(), Some("viewBox"));
}
