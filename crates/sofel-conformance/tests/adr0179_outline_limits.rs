//! The outline point and contour limits compared with pinned FreeType
//! (root ADR 0179).
#![allow(clippy::unwrap_used)]

#[path = "../../sofel-outline/tests/support/adr0179_fonts.rs"]
mod fonts;

use std::process::Command;

use sofel_conformance::{outline, paths};
use sofel_font::Font;
use sofel_outline::{Outlines, Scratch};

/// The `ft-dump --outline SIZE` lines of glyph `glyph`, errors as `error`.
fn freetype(bytes: &[u8], size: &str, name: &str, glyph: u32) -> Vec<String> {
    let path = std::env::temp_dir().join(format!("sofel-adr0179-{name}-{}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let output = Command::new(paths::ft_dump())
        .args(["--outline", size])
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let faces = outline::parse(&String::from_utf8(output.stdout).unwrap()).unwrap();
    faces.get(&0).unwrap().glyphs.get(&glyph).cloned().unwrap()
}

fn sofel(bytes: &[u8], size: &str, glyph: u32) -> Vec<String> {
    let font = Font::new(bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    outline::sofel_glyph(
        &outlines,
        glyph,
        outline::scale_for(&font, size),
        &mut Scratch::default(),
    )
}

fn drawn(lines: &[String]) -> bool {
    lines.iter().all(|line| line != "error")
}

/// The rows of the boundary table about point and contour counts: the
/// name, the font, the glyph and whether it is drawn.
fn boundary_inputs() -> Vec<(&'static str, Vec<u8>, u32, bool)> {
    let pair = |first: usize, second: usize| {
        fonts::glyf_font(&[
            Vec::new(),
            fonts::composite(&[2, 3]),
            fonts::simple(&[first]),
            fonts::simple(&[second]),
        ])
    };
    let cff = |charstring: Vec<u8>| fonts::cff_font(&[charstring], &[]);
    vec![
        (
            "simple-65531",
            fonts::glyf_font(&[Vec::new(), fonts::simple(&[65531])]),
            1,
            true,
        ),
        (
            "simple-65532",
            fonts::glyf_font(&[Vec::new(), fonts::simple(&[65532])]),
            1,
            false,
        ),
        (
            "contours-4095",
            fonts::glyf_font(&[Vec::new(), fonts::simple(&[1; 4095])]),
            1,
            false,
        ),
        ("composite-65535", pair(32766, 32765), 1, true),
        ("composite-65536", pair(32766, 32766), 1, false),
        ("cff-points-65535", cff(fonts::cff_points(65534)), 1, true),
        ("cff-points-65536", cff(fonts::cff_points(65536)), 1, false),
        (
            "cff-contours-65536",
            cff(fonts::cff_contours(65536)),
            1,
            false,
        ),
    ]
}

#[test]
fn adr0179_i1_i2_point_limit_matches_freetype() {
    for (name, bytes, glyph, want) in boundary_inputs() {
        for size in ["unscaled", "16"] {
            let reference = freetype(&bytes, size, name, glyph);
            let actual = sofel(&bytes, size, glyph);
            assert_eq!(drawn(&reference), want, "FreeType {name} {size}");
            assert_eq!(drawn(&actual), want, "sofel {name} {size}");
            if want {
                assert!(reference == actual, "outline {name} {size}");
            }
        }
    }
}
