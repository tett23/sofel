//! The Type 1 and CID charstring limits compared with pinned FreeType
//! (sofel ADR 0176).
#![allow(clippy::unwrap_used)]

#[path = "../../sofel-type1/tests/support/type1_limits.rs"]
#[allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation)]
mod limits;
#[path = "../../sofel-type1/tests/support/type1_triangle.rs"]
mod triangle;

use std::collections::BTreeMap;
use std::process::Command;

use sofel_conformance::{outline, paths};
use sofel_font::{CidFace, Type1Face, Type1Source};
use sofel_geom::{Command as PathCommand, Fixed, FnPen, div_fix};
use sofel_outline::{OutlineError, OutlineInfo, Scale, draw_cid, draw_type1};

const ACUTE: [u8; 16] = [
    169, 248, 136, 13, 159, 247, 42, 21, 179, 139, 5, 119, 169, 5, 9, 14,
];

/// The `ft-dump --outline SIZE` lines of each glyph, errors as `error`.
fn freetype(bytes: &[u8], size: &str, name: &str) -> BTreeMap<u32, Vec<String>> {
    let path = std::env::temp_dir().join(format!("sofel-adr0176-{name}-{}", std::process::id()));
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
    faces.get(&0).unwrap().glyphs.clone()
}

fn scale(size: &str) -> Scale {
    size.parse::<i32>().map_or(Scale::Unscaled, |ppem| {
        let factor = Fixed(div_fix(ppem.saturating_mul(64), 1000));
        Scale::Scaled {
            x: factor,
            y: factor,
        }
    })
}

/// The lines sofel draws for one glyph, in the `ft-dump --outline` form.
fn lines(
    draw: impl FnOnce(&mut FnPen<&mut dyn FnMut(PathCommand)>) -> Result<OutlineInfo, OutlineError>,
) -> Vec<String> {
    let mut commands = Vec::new();
    let mut push = |command: PathCommand| commands.push(command);
    let result = draw(&mut FnPen(&mut push));
    let Ok(info) = result else {
        return vec!["error".to_string()];
    };
    let b = info.cbox;
    commands
        .into_iter()
        .map(|command| match command {
            PathCommand::MoveTo(p) => format!("M {} {}", p.x, p.y),
            PathCommand::LineTo(p) => format!("L {} {}", p.x, p.y),
            PathCommand::QuadTo(c, p) => format!("Q {} {} {} {}", c.x, c.y, p.x, p.y),
            PathCommand::CubicTo(a, b, p) => {
                format!("C {} {} {} {} {} {}", a.x, a.y, b.x, b.y, p.x, p.y)
            }
            PathCommand::Close => "Z".to_string(),
        })
        .chain([
            format!("overlap {}", u8::from(info.overlap)),
            format!("cbox {} {} {} {}", b.x_min, b.y_min, b.x_max, b.y_max),
        ])
        .collect()
}

fn type1_lines(bytes: &[u8], binary: bool, size: &str) -> BTreeMap<u32, Vec<String>> {
    let source = if binary {
        Type1Source::parse_pfb(bytes, bytes.len().saturating_mul(8)).unwrap()
    } else {
        Type1Source::parse_pfa(bytes, bytes.len()).unwrap()
    };
    let face = Type1Face::new(&source).unwrap();
    (0..face.num_glyphs())
        .map(|glyph| {
            (
                u32::try_from(glyph).unwrap(),
                lines(|pen| draw_type1(&face, glyph, scale(size), pen)),
            )
        })
        .collect()
}

fn cid_lines(bytes: &[u8], size: &str) -> BTreeMap<u32, Vec<String>> {
    let face = CidFace::parse(bytes, bytes.len()).unwrap();
    BTreeMap::from([(0, lines(|pen| draw_cid(&face, 0, scale(size), pen)))])
}

fn drawn(glyph_lines: &[String]) -> bool {
    glyph_lines.iter().all(|line| line != "error")
}

/// The Type 1 inputs of the boundary rows, each with the glyph to load and
/// whether FreeType and sofel draw it.
fn boundary_inputs() -> Vec<(&'static str, Vec<u8>, u32, bool)> {
    let subrs = limits::weight_subrs();
    let face = |glyphs: &[(&str, Vec<u8>)]| limits::pfa(-1, &subrs, glyphs);
    let chain = |levels: usize| {
        let (subrs, main) = limits::chain(levels);
        limits::pfa(-1, &subrs, &[("A", main)])
    };
    let seac_chain = |levels: usize| {
        let (subrs, main) = limits::chain(levels);
        limits::pfa(
            -1,
            &subrs,
            &[
                ("A", main),
                ("acute", ACUTE.to_vec()),
                ("seac", limits::seac_glyph(9)),
            ],
        )
    };
    let seac = |before: u64| {
        face(&[
            ("A", limits::glyph(9_999_999, 1)),
            ("acute", limits::glyph(9_999_999, 1)),
            ("seac", limits::seac_glyph(before)),
        ])
    };
    vec![
        ("depth-16", chain(16), 1, true),
        ("depth-17", chain(17), 1, false),
        (
            "weight-19999999",
            face(&[("A", limits::glyph(9_999_999, 1))]),
            1,
            true,
        ),
        (
            "weight-20000000",
            face(&[("A", limits::glyph(10_000_000, 0))]),
            1,
            false,
        ),
        (
            "outline-19999999",
            face(&[("A", limits::glyph(9_000_000, 1_999_999))]),
            1,
            true,
        ),
        (
            "outline-20000000",
            face(&[("A", limits::glyph(9_000_000, 2_000_000))]),
            1,
            false,
        ),
        ("seac-19999999", seac(19_999_999), 3, true),
        ("seac-20000000", seac(20_000_000), 3, false),
        ("seac-components-19999999", seac(9), 3, true),
        ("seac-depth-16", seac_chain(16), 3, true),
    ]
}

#[test]
fn adr0176_a3_limits_match_freetype() {
    let inputs = boundary_inputs();
    for (name, bytes, glyph, want) in &inputs {
        let reference = freetype(bytes, "16", name);
        assert_eq!(
            drawn(reference.get(glyph).unwrap()),
            *want,
            "FreeType {name}"
        );
    }
    for (name, bytes, glyph, want) in &inputs {
        let actual = type1_lines(bytes, false, "16");
        assert_eq!(drawn(actual.get(glyph).unwrap()), *want, "sofel {name}");
    }
}

#[test]
fn adr0176_i4_i5_outlines_match_freetype() {
    let mut type1 = vec![
        ("triangle", triangle::sample().0),
        (
            "seac",
            triangle::with_glyphs(
                &[
                    (
                        "A",
                        &[
                            139, 248, 136, 13, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 39, 5,
                            9, 14,
                        ],
                    ),
                    ("acute", &ACUTE),
                    (
                        "B",
                        &[149, 248, 136, 13, 169, 219, 159, 204, 247, 86, 12, 6],
                    ),
                ],
                &[(65, "A"), (66, "B")],
            )
            .0,
        ),
    ];
    type1.extend(
        boundary_inputs()
            .into_iter()
            .filter(|(name, ..)| name.starts_with("depth-16") || name.starts_with("seac-depth"))
            .map(|(name, bytes, ..)| (name, bytes)),
    );
    for (name, bytes) in &type1 {
        for size in ["unscaled", "16"] {
            assert_eq!(
                type1_lines(bytes, false, size),
                freetype(bytes, size, name),
                "{name} {size}"
            );
        }
    }
    let cmr10 = paths::testdata().join("extra-fonts/fonts/cmr10.pfb");
    paths::require(&cmr10, "cmr10.pfb").unwrap();
    let bytes = std::fs::read(&cmr10).unwrap();
    assert_eq!(
        type1_lines(&bytes, true, "unscaled"),
        freetype(&bytes, "unscaled", "cmr10.pfb"),
        "cmr10"
    );
    let triangle_subr = vec![239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 39, 5, 9, 11];
    let (depth_subrs, depth_main) = limits::chain(16);
    for (name, bytes) in [
        (
            "cid-callsubr",
            limits::cid(&[triangle_subr], &[139, 248, 136, 13, 139, 10, 14]),
        ),
        ("cid-depth-16", limits::cid(&depth_subrs, &depth_main)),
    ] {
        for size in ["unscaled", "16"] {
            assert_eq!(
                cid_lines(&bytes, size),
                freetype(&bytes, size, name),
                "{name} {size}"
            );
        }
    }
}
