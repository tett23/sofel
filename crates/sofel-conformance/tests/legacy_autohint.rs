//! FreeType's automatic hinter on faces that are not sfnt (sofel ADR 0064
//! I1 and I2, root ADR 0100's common face): Type 1, CID-keyed Type 1,
//! Type 42, PFR and bare CFF. For every glyph of each face, the slot before
//! rendering (advance, points, tags and contour ends) and the bitmap of the
//! render mode of the target's name are compared with `ft-dump --auto-hint`
//! for the five load targets, with the module properties left at their
//! defaults and with the automatic hinter's stem darkening and x-height
//! increase set (sofel ADR 0086). `SOFEL_AUTOHINT_FAILURES` names a file
//! for the full list of mismatches.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use sofel_conformance::paths;
use sofel_font::FaceData;
use sofel_font::read::GlyphId;
use sofel_outline::{AutoHintCache, HintProperties, HintTarget, Scratch, load_face_auto_hinted};
use sofel_raster::Rasterizer;

#[path = "support/autohint_render.rs"]
mod autohint_render;
#[path = "support/legacy_inputs.rs"]
mod legacy_inputs;
#[path = "../../sofel-cli/tests/support/pfr.rs"]
#[allow(dead_code)]
mod pfr_fixture;
#[path = "../../sofel-type1/tests/support/type1_triangle.rs"]
mod triangle;

const TARGETS: [(&str, HintTarget); 5] = [
    ("normal", HintTarget::Normal),
    ("light", HintTarget::Light),
    ("mono", HintTarget::Mono),
    ("lcd", HintTarget::Lcd),
    ("lcd-v", HintTarget::VerticalLcd),
];

const PPEMS: (u16, u16) = (6, 24);

/// The FreeType property of each configuration and the same setting as a
/// per-load value.
fn configurations() -> Vec<(Option<&'static str>, HintProperties)> {
    let mut darkening = HintProperties::default();
    darkening.autofitter.no_stem_darkening = false;
    let x_height = HintProperties {
        increase_x_height: 10,
        ..HintProperties::default()
    };
    vec![
        (None, HintProperties::default()),
        (Some("autofitter:no-stem-darkening=0"), darkening),
        (Some("autofitter:increase-x-height=10"), x_height),
    ]
}

/// `ft-dump --auto-hint` lines of one face and target, keyed by ppem and glyph.
fn reference(
    path: &Path,
    face: u32,
    target: &str,
    property: Option<&str>,
) -> BTreeMap<(u16, u32), Vec<String>> {
    let mut command = Command::new(paths::ft_dump());
    command.args([
        "--auto-hint",
        &PPEMS.0.to_string(),
        &PPEMS.1.to_string(),
        target,
    ]);
    command.arg(format!("--face={face}"));
    if let Some(property) = property {
        command.arg(format!("--hint-property={property}"));
    }
    let out = command.arg(path).output().unwrap();
    assert!(
        out.status.success(),
        "{}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let mut map = BTreeMap::new();
    let mut size = 0u16;
    let mut glyph = None;
    let mut lines = Vec::new();
    for line in String::from_utf8(out.stdout).unwrap().lines() {
        if let Some(rest) = line.strip_prefix("size ") {
            if let Some(g) = glyph.take() {
                map.insert((size, g), std::mem::take(&mut lines));
            }
            size = rest.parse().unwrap();
        } else if let Some(rest) = line.strip_prefix("glyph ") {
            if let Some(g) = glyph.replace(rest.parse().unwrap()) {
                map.insert((size, g), std::mem::take(&mut lines));
            }
        } else {
            lines.push(line.to_string());
        }
    }
    if let Some(g) = glyph {
        map.insert((size, g), lines);
    }
    map
}

/// The inputs: the synthetic faces of root ADR 0100, a Type 1 triangle with
/// blue zones and standard stems, and the real cmr10 Type 1 font.
fn inputs(dir: &Path) -> Vec<(String, std::path::PathBuf)> {
    let mut inputs = Vec::new();
    for (name, bytes) in legacy_inputs::synthetic_outline_inputs() {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        inputs.push((name.to_string(), path));
    }
    let (pfa, _) = triangle::with_glyph_program_and_blues_private(
        &[
            139, 248, 136, 13, 239, 189, 1, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 139, 5, 9,
            14,
        ],
        "[100 120]",
        "/StdHW [20] def\n/StdVW [160] def\n",
    );
    let path = dir.join("triangle.pfa");
    std::fs::write(&path, pfa).unwrap();
    inputs.push(("triangle.pfa".to_string(), path));
    let cmr10 = paths::testdata().join("extra-fonts/fonts/cmr10.pfb");
    assert!(
        cmr10.exists(),
        "{} is missing; run scripts/fetch-fonts.sh",
        cmr10.display()
    );
    inputs.push(("cmr10.pfb".to_string(), cmr10));
    inputs
}

#[test]
fn adr0064_i1_i2_auto_hinted_legacy_faces_match_freetype() {
    paths::require(&paths::ft_dump(), "ft-dump").unwrap();
    let dir = std::env::temp_dir().join(format!("sofel-legacy-autohint-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let (mut compared, mut loaded) = (0u64, BTreeMap::<String, u64>::new());
    let mut failures = Vec::new();
    for (name, path) in inputs(&dir) {
        let bytes = std::fs::read(&path).unwrap();
        let data = FaceData::new(&bytes).unwrap();
        for index in 0..data.face_count().unwrap() {
            let opened = data.open(index).unwrap();
            let face = opened.as_face();
            // The PostScript and PFR loaders set FT_OUTLINE_HIGH_PRECISION
            // below 24 ppem even with FT_LOAD_NO_SCALE; the TrueType loader
            // of a Type 42 face does not.
            let high_precision = !matches!(face, sofel_font::Face::Type42(_));
            for (property, properties) in configurations() {
                for (target_name, target) in TARGETS {
                    let mut cache = AutoHintCache::for_face(face, &properties).unwrap();
                    let expected = reference(&path, index, target_name, property);
                    for (&(ppem, gid), expected) in &expected {
                        compared += 1;
                        let mut actual = Vec::new();
                        match load_face_auto_hinted(
                            face,
                            GlyphId(gid),
                            ppem,
                            target,
                            &mut cache,
                            &properties,
                            &mut scratch,
                        ) {
                            Err(e) => actual.push(format!("error {e:?}")),
                            Ok((info, advance)) => {
                                actual.push(format!("advance {advance} 0"));
                                for (p, tag) in scratch.points().iter().zip(scratch.point_tags()) {
                                    actual.push(format!("point {} {} {tag}", p.x, p.y));
                                }
                                for end in scratch.contour_ends() {
                                    actual.push(format!("end {end}"));
                                }
                                actual.extend(autohint_render::render(
                                    info,
                                    &scratch,
                                    ppem,
                                    target,
                                    high_precision,
                                    &mut raster,
                                ));
                            }
                        }
                        let both_errors = expected.first().is_some_and(|l| l.starts_with("error"))
                            && actual.first().is_some_and(|l| l.starts_with("error"));
                        if both_errors {
                            continue;
                        }
                        *loaded.entry(name.clone()).or_default() += 1;
                        if &actual != expected {
                            let at = actual
                                .iter()
                                .zip(expected)
                                .position(|(a, b)| a != b)
                                .unwrap_or(actual.len().min(expected.len()));
                            failures.push(format!(
                                "{name}/{index}:{}:{target_name}:{ppem}:{gid} line {at}: sofel {:?} freetype {:?}",
                                property.unwrap_or("default"),
                                actual.get(at),
                                expected.get(at)
                            ));
                        }
                    }
                }
            }
        }
    }
    eprintln!(
        "legacy autohint: {compared} slots compared, loaded {loaded:?}, {} mismatched",
        failures.len()
    );
    for failure in failures.iter().take(40) {
        eprintln!("{failure}");
    }
    if let Some(out) = std::env::var_os("SOFEL_AUTOHINT_FAILURES") {
        std::fs::write(out, failures.join("\n")).unwrap();
    }
    for name in [
        "synthetic.cff",
        "synthetic.cid",
        "synthetic.t42",
        "triangle.pfr",
        "triangle.pfa",
        "cmr10.pfb",
    ] {
        assert!(
            loaded.get(name).is_some_and(|&n| n > 0),
            "{name}: nothing loaded"
        );
    }
    assert!(failures.is_empty(), "{} mismatches", failures.len());
}

/// `sofel hint --engine auto` on the faces that are not sfnt prints the
/// slot of `ft-dump --hint-slot PPEM GLYPH auto TARGET`, with and without a
/// module property (sofel ADR 0064 I1, ADR 0086 I2).
#[test]
fn adr0064_i1_cli_auto_engine_hints_legacy_faces_like_freetype() {
    paths::require(&paths::ft_dump(), "ft-dump").unwrap();
    let dir =
        std::env::temp_dir().join(format!("sofel-legacy-autohint-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, path) in inputs(&dir) {
        if name == "bitmap.pfr" {
            continue;
        }
        // The synthetic CID face has one glyph.
        let glyph = if name.ends_with(".cid") { "0" } else { "1" };
        for target in ["normal", "light", "mono", "lcd", "lcd-v"] {
            for property in [None, Some("autofitter:no-stem-darkening=0")] {
                let mut args: Vec<std::ffi::OsString> = [
                    "--engine", "auto", "--ppem", "16", "--glyph", glyph, "--target", target,
                ]
                .into_iter()
                .map(std::ffi::OsString::from)
                .collect();
                if let Some(property) = property {
                    args.push("--hint-property".into());
                    args.push(property.into());
                }
                args.push(path.as_os_str().to_owned());
                let (mut actual, mut error) = (Vec::new(), Vec::new());
                let status = sofel_cli::hint::run(&args, &mut actual, &mut error);
                let mut command = Command::new(paths::ft_dump());
                command.args(["--hint-slot", "16", glyph, "auto", target]);
                if let Some(property) = property {
                    command.arg(format!("--hint-property={property}"));
                }
                let expected = command.arg(&path).output().unwrap();
                assert!(expected.status.success(), "{name} {target}");
                assert_eq!(
                    status,
                    0,
                    "{name} {target}: {}",
                    String::from_utf8_lossy(&error)
                );
                assert_eq!(
                    String::from_utf8(actual).unwrap(),
                    String::from_utf8(expected.stdout).unwrap(),
                    "{name} {target} {property:?}"
                );
            }
        }
    }
}

/// An sfnt face through the common face entry point is the
/// [`sofel_outline::Outlines`] load at the default location.
#[test]
fn adr0064_i1_face_auto_hint_of_sfnt_is_the_outlines_load() {
    let bytes = std::fs::read(paths::testdata().join("extra-fonts/fonts/caveat.ttf")).unwrap();
    let data = FaceData::new(&bytes).unwrap();
    let opened = data.open(0).unwrap();
    let face = opened.as_face();
    let font = sofel_font::Font::new(&bytes, 0).unwrap();
    let outlines = sofel_outline::Outlines::new(font.default_instance());
    let properties = HintProperties {
        increase_x_height: 12,
        ..HintProperties::default()
    };
    let mut face_cache = AutoHintCache::for_face(face, &properties).unwrap();
    let mut cache = AutoHintCache::new_with_properties(&outlines, &properties).unwrap();
    let (mut a, mut b) = (Scratch::default(), Scratch::default());
    for glyph in 0..font.num_glyphs() {
        let expected = outlines.load_auto_hinted_with_properties(
            GlyphId(glyph),
            11,
            HintTarget::Normal,
            &mut cache,
            &mut b,
            &properties,
        );
        let actual = load_face_auto_hinted(
            face,
            GlyphId(glyph),
            11,
            HintTarget::Normal,
            &mut face_cache,
            &properties,
            &mut a,
        );
        assert_eq!(actual, expected, "{glyph}");
        assert_eq!(a.points(), b.points(), "{glyph}");
        assert_eq!(a.point_tags(), b.point_tags(), "{glyph}");
        assert_eq!(a.contour_ends(), b.contour_ends(), "{glyph}");
    }
}
