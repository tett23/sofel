//! PostScript module properties against pinned FreeType (root ADR 0086).
#![allow(clippy::unwrap_used)]

#[path = "../../sofel-type1/tests/support/type1_triangle.rs"]
mod triangle;

use sofel_conformance::paths;
use sofel_font::{Type1Face, Type1Source};
use sofel_geom::{Command, Fixed, FnPen, div_fix};
use sofel_outline::{HintProperties, HintTarget, Scale, draw_type1_native_with_properties};

#[test]
fn adr0086_i2_type1_darkening_matches_freetype_slot() {
    let (pfa, _) = triangle::with_glyph_program_and_blues_private(
        &[
            139, 248, 136, 13, 239, 189, 1, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 139, 5, 9,
            14,
        ],
        "[100 120]",
        "/StdHW [20] def\n/StdVW [160] def\n",
    );
    let path = std::env::temp_dir().join(format!(
        "sofel-adr0086-type1-darkening-{}.pfa",
        std::process::id()
    ));
    std::fs::write(&path, &pfa).unwrap();
    let source = Type1Source::parse_pfa(&pfa, 4096).unwrap();
    let face = Type1Face::new(&source).unwrap();
    let scale = Fixed(div_fix(16 * 64, 1000));
    let mut properties = HintProperties::default();
    properties.type1.no_stem_darkening = false;
    let mut commands = Vec::new();
    let (_, advance) = draw_type1_native_with_properties(
        &face,
        1,
        Scale::Scaled { x: scale, y: scale },
        HintTarget::Light,
        &properties,
        &mut FnPen(|command| commands.push(command)),
    )
    .unwrap();
    let mut points = Vec::new();
    for command in commands {
        match command {
            Command::MoveTo(point) | Command::LineTo(point) => points.push(point),
            Command::Close => {
                if points.last() == points.first() {
                    points.pop();
                }
            }
            other => assert_eq!(other, Command::Close),
        }
    }
    let mut actual = format!("advance {advance} 0\n");
    for point in &points {
        actual.push_str(&format!("point {} {} 1\n", point.x, point.y));
    }
    actual.push_str(&format!("end {}\n", points.len() - 1));
    let reference = std::process::Command::new(paths::ft_dump())
        .args(["--hint-slot", "16", "1", "native", "light"])
        .arg("--hint-property=type1:no-stem-darkening=0")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        reference.status.success(),
        "{}",
        String::from_utf8_lossy(&reference.stderr)
    );
    assert_eq!(actual, String::from_utf8(reference.stdout).unwrap());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn adr0086_i2_type1_darkening_curves_and_targets_match_freetype() {
    let samples: &[&[u8]] = &[
        // No stems, closed rectangle.
        &[
            139, 248, 136, 13, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 139, 5, 9, 14,
        ],
        // One curve followed by a closing line.
        &[
            139, 248, 136, 13, 239, 239, 21, 239, 139, 239, 239, 139, 239, 8, 251, 92, 139, 5, 9,
            14,
        ],
    ];
    let mut properties = HintProperties::default();
    properties.type1.no_stem_darkening = false;
    properties.type1.darkening_parameters = [0, 500, 0, 500, 0, 500, 0, 500];
    for (sample, &program) in samples.iter().enumerate() {
        let (pfa, _) = triangle::with_glyph_program(program);
        let path = std::env::temp_dir().join(format!(
            "sofel-adr0086-type1-darkening-shape-{sample}-{}.pfa",
            std::process::id()
        ));
        std::fs::write(&path, &pfa).unwrap();
        let source = Type1Source::parse_pfa(&pfa, 4096).unwrap();
        let face = Type1Face::new(&source).unwrap();
        for ppem in [8, 16, 32] {
            let scale = Fixed(div_fix(ppem * 64, 1000));
            for (name, target) in [
                ("normal", HintTarget::Normal),
                ("light", HintTarget::Light),
                ("mono", HintTarget::Mono),
                ("lcd", HintTarget::Lcd),
                ("lcd-v", HintTarget::VerticalLcd),
            ] {
                let mut commands = Vec::new();
                let (_, advance) = draw_type1_native_with_properties(
                    &face,
                    1,
                    Scale::Scaled { x: scale, y: scale },
                    target,
                    &properties,
                    &mut FnPen(|command| commands.push(command)),
                )
                .unwrap();
                let mut points = Vec::new();
                for command in commands {
                    match command {
                        Command::MoveTo(point) | Command::LineTo(point) => points.push((point, 1)),
                        Command::CubicTo(c1, c2, point) => {
                            points.extend([(c1, 2), (c2, 2), (point, 1)]);
                        }
                        Command::Close => {
                            if points.last() == points.first() {
                                points.pop();
                            }
                        }
                        other => assert_eq!(other, Command::Close),
                    }
                }
                let mut actual = format!("advance {advance} 0\n");
                for (point, tag) in &points {
                    actual.push_str(&format!("point {} {} {tag}\n", point.x, point.y));
                }
                actual.push_str(&format!("end {}\n", points.len() - 1));
                let reference = std::process::Command::new(paths::ft_dump())
                    .args(["--hint-slot", &ppem.to_string(), "1", "native", name])
                    .args([
                        "--hint-property=type1:no-stem-darkening=0",
                        "--hint-property=type1:darkening-parameters=0,500,0,500,0,500,0,500",
                    ])
                    .arg(&path)
                    .output()
                    .unwrap();
                assert!(
                    reference.status.success(),
                    "{}",
                    String::from_utf8_lossy(&reference.stderr)
                );
                assert_eq!(
                    actual,
                    String::from_utf8(reference.stdout).unwrap(),
                    "shape {sample}, ppem {ppem}, target {name}"
                );
            }
        }
        std::fs::remove_file(path).unwrap();
    }
}
