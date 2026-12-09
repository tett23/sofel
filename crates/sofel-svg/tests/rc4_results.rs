#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::arithmetic_side_effects
)]
//! `parse_glyph` and `parse_shapes` return the same values as in
//! v1.0.0-rc4 (root ADR 0200 I8).
//!
//! `tests/data/adr0200-i8-rc4.txt` was written by this test from the
//! v1.0.0-rc4 code, with `SOFEL_ADR0200_I8_WRITE=1`, before root ADR 0200
//! was implemented. Do not rewrite it from later code.
use sofel_svg::{document, parse_glyph, parse_shapes};
use std::fmt::Write as _;

const GOLDEN: &str = include_str!("data/adr0200-i8-rc4.txt");

/// The documents of the sofel-svg tests and of the SVG conformance inputs
/// (`crates/sofel-conformance/src/svg_input.rs`).
fn inputs() -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let mut add = |name: &str, data: &[u8]| out.push((name.to_owned(), data.to_vec()));
    // Conformance inputs.
    add(
        "external.svg",
        include_bytes!("../../../conformance/svg/external.svg"),
    );
    add(
        "geometry.svg",
        include_bytes!("../../../conformance/svg/geometry.svg"),
    );
    add(
        "gradients.svg",
        include_bytes!("../../../conformance/svg/gradients.svg"),
    );
    add(
        "references.svg",
        include_bytes!("../../../conformance/svg/references.svg"),
    );
    add(
        "script.svg",
        include_bytes!("../../../conformance/svg/script.svg"),
    );
    add(
        "style.svg",
        include_bytes!("../../../conformance/svg/style.svg"),
    );
    add(
        "two-glyphs.svg",
        include_bytes!("../../../conformance/svg/two-glyphs.svg"),
    );
    let gz = document(
        include_bytes!("../../../conformance/svg/two-glyphs.svg.gz"),
        1 << 20,
    )
    .expect("the gzip fixture expands");
    add("two-glyphs.svg.gz", &gz);
    add(
        "svg_input.rs selection",
        br##"<svg><defs><linearGradient id="g"><stop stop-color="red"/></linearGradient></defs>
            <g id="glyph1"><rect width="4" height="4" fill="url(#g)"/></g>
            <g id="glyph2"><circle cx="6" cy="6" r="1" fill="url(#g)"/></g></svg>"##,
    );
    add("svg_input.rs empty", b"<svg/>");
    // glyph_tree.rs.
    add(
        "glyph_tree shared",
        br##"<svg viewBox="0 0 40 20"><g fill="red"><g id="glyph1">
        <use href="#later"/><rect width="2" height="2" style="fill:blue;fill-opacity:0.5"/>
        <rect width="1" height="1" fill="context-fill"/></g></g>
        <defs><rect id="later" width="1" height="1"/></defs>
        <rect id="glyph2" width="2" height="2"/></svg>"##,
    );
    add(
        "glyph_tree cycle",
        br##"<svg><g id="glyph1"><use href="#cycle"/><script><rect width="9" height="9"/></script><rect width="1" height="1" fill="red"/></g><g id="cycle"><use href="#cycle"/></g></svg>"##,
    );
    for element in ["script", "metadata", "foreignObject"] {
        let document = format!(
            r#"<svg><{element}><rect id="glyph1" width="3" height="2"/></{element}></svg>"#
        );
        add(&format!("glyph_tree {element}"), document.as_bytes());
    }
    add(
        "glyph_tree hidden",
        br#"<svg><g display="none"><rect id="glyph1" width="3" height="2"/></g></svg>"#,
    );
    add(
        "glyph_tree clipped",
        br##"<svg><defs><clipPath id="window"><rect width="1" height="2"/></clipPath></defs><g clip-path="url(#window)"><rect id="glyph1" width="3" height="2"/></g></svg>"##,
    );
    let mut repeated = String::from(
        r##"<svg><g id="glyph1"><use href="#n20"/></g><defs><rect id="n0" width="1" height="1"/>"##,
    );
    for i in 1..=20 {
        write!(
            repeated,
            r##"<g id="n{i}"><use href="#n{}"/><use href="#n{}"/></g>"##,
            i - 1,
            i - 1
        )
        .unwrap();
    }
    repeated.push_str("</defs></svg>");
    add("glyph_tree repeated use", repeated.as_bytes());
    // shapes.rs.
    add(
        "shapes document",
        br##"<svg xmlns="http://www.w3.org/2000/svg"><g id="glyph19" transform="matrix(120 0 0 120 37.5 -950)"><defs><linearGradient id="lg1"><stop offset="5%" stop-color="gold" stop-opacity="0.5"/><stop offset="95%" stop-color="red"/></linearGradient><linearGradient id="lg2" gradientTransform="rotate(90)"><stop offset="0.05" stop-color="gold"/><stop offset="0.95" stop-color="red" stop-opacity="0.5"/></linearGradient><radialGradient id="rg1"><stop offset="0.0" stop-color="gold"/><stop offset="0.85" stop-color="red" stop-opacity="0.5"/><stop offset="1.0" stop-color="white" stop-opacity="0.7"/></radialGradient></defs><rect x="1" y="4.5" width="8" height="1" fill="url(#lg1)"/><rect x="4.5" y="1" width="1" height="8" fill="url(#lg2)"/><circle cx="5" cy="5" r="2" fill="url(#rg1)"/></g></svg>"##,
    );
    add(
        "shapes own defs",
        br##"<svg><g id="glyph19"><defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)"/></g><g id="glyph26"><defs><linearGradient id="g"><stop offset="0" stop-color="gold"/></linearGradient></defs><circle cx="5" cy="5" r="2" fill="url(#g)"/></g></svg>"##,
    );
    // path_transforms.rs.
    let paths = [
        ("M1,2 3,2 v2 h-2Z", "translate(5 7) scale(2 3)"),
        ("M1,2 3,2 v2 h-2Z", "scale(2 3) translate(5 7)"),
        ("M.5-1q.5 2 2 0t2 0c1-2 2-2 3 0s2 2 3 0z", ""),
        (
            "M.5 -1 Q1 1 2.5 -1 Q4 -3 4.5 -1 C5.5 -3 6.5 -3 7.5 -1 C8.5 1 9.5 1 10.5 -1 Z",
            "",
        ),
        ("m1e1 2e0 l1 0z", "rotate(90 10 2)"),
        ("M10 2 V3 Z", ""),
        ("", ""),
        ("L1 2", ""),
        ("M1", ""),
        ("M0 0 Q1 1", ""),
        ("M0 0 L1e99 1", ""),
        ("M0 0 Z 5", ""),
        ("M0 0 A4 4 0 0 1 4 4Z", ""),
        ("M0 0 A4 4 0 0 0 4 4Z", ""),
        ("M0 0 a4 4 0 014 4Z", ""),
        ("M0 0 A4 4 0 1 1 4 4Z", ""),
        ("M0 0 A0 4 0 0 1 4 4Z", ""),
        ("M0 0 L4 4Z", ""),
        ("M0 0 A4 4 0 1 1 0 0 L4 4Z", ""),
        ("M0 0 A1 2 37 0 0 30 40Z", ""),
        ("M0 0 A1 2 37 0 1 30 40Z", ""),
        ("M0 0 A1 2 37 1 0 30 40Z", ""),
        ("M0 0 A1 2 37 1 1 30 40Z", ""),
        ("M0 0L0 1Z", "skewX(45)"),
        ("M0 0L1 1Z", ""),
        ("M0 0L1 0Z", "skewY(45)"),
    ];
    for (d, transform) in paths {
        let document = format!(
            r##"<svg><defs><linearGradient id="g"><stop stop-color="red"/></linearGradient></defs><g id="glyph1" transform="{transform}"><path d="{d}" fill="url(#g)"/></g></svg>"##
        );
        add(
            &format!("path_transforms d={d:?} transform={transform:?}"),
            document.as_bytes(),
        );
    }
    // paint_commands.rs.
    add(
        "paint_commands",
        br##"<svg viewBox="0 0 4 4"><defs><linearGradient id="g"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient><clipPath id="c"><rect width="2" height="2"/></clipPath><path id="p" d="M0 0 L3 0 L0 3 Z" fill="context-fill"/></defs><g id="glyph1" transform="translate(1,0)" clip-path="url(#c)"><use href="#p"/><rect width="3" height="3" fill="url(#g)"/></g><rect id="glyph2" width="3" height="3" fill="white"/></svg>"##,
    );
    out
}

fn results() -> String {
    let mut out = String::new();
    for (name, data) in inputs() {
        for glyph in 0..=30 {
            let shapes = parse_shapes(&data, glyph);
            let scenes = [(1000, [5, 6, 7, 255]), (80, [0, 255, 0, 255])]
                .map(|(upem, foreground)| parse_glyph(&data, glyph, upem, foreground));
            if shapes.as_ref().is_ok_and(|s| s.shapes.is_empty())
                && scenes
                    .iter()
                    .all(|s| s.as_ref().is_ok_and(|s| s.scene.shapes.is_empty()))
            {
                continue;
            }
            writeln!(out, "{name} glyph{glyph} parse_shapes {shapes:?}").unwrap();
            for scene in scenes {
                writeln!(out, "{name} glyph{glyph} parse_glyph {scene:?}").unwrap();
            }
        }
    }
    out
}

#[test]
fn adr0200_i8_glyph_paths_match_rc4() {
    let actual = results();
    if std::env::var_os("SOFEL_ADR0200_I8_WRITE").is_some() {
        std::fs::write(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/adr0200-i8-rc4.txt"),
            &actual,
        )
        .unwrap();
        return;
    }
    for (line, (a, e)) in actual.lines().zip(GOLDEN.lines()).enumerate() {
        assert_eq!(a, e, "line {}", line + 1);
    }
    assert_eq!(actual.lines().count(), GOLDEN.lines().count());
}
