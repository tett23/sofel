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
    let args = [
        "--engine",
        "native",
        "--ppem",
        "16",
        "--glyph",
        "1",
        "--target",
        "light",
        "--hint-property",
        "type1:no-stem-darkening=0",
        path.to_str().unwrap(),
    ]
    .map(std::ffi::OsString::from);
    let (mut cli, mut error) = (Vec::new(), Vec::new());
    assert_eq!(
        sofel_cli::hint::run(&args, &mut cli, &mut error),
        0,
        "{}",
        String::from_utf8_lossy(&error)
    );
    assert_eq!(cli, actual.as_bytes());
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

#[test]
fn adr0086_i2_cli_cff_darkening_matches_freetype_slot() {
    let path = paths::testdata().join("extra-fonts/fonts/source-serif.otf");
    let args = [
        "--engine",
        "native",
        "--ppem",
        "16",
        "--glyph",
        "10",
        "--target",
        "light",
        "--hint-property",
        "cff:no-stem-darkening=0",
    ]
    .into_iter()
    .map(std::ffi::OsString::from)
    .chain(core::iter::once(path.as_os_str().to_owned()))
    .collect::<Vec<_>>();
    let (mut actual, mut error) = (Vec::new(), Vec::new());
    assert_eq!(
        sofel_cli::hint::run(&args, &mut actual, &mut error),
        0,
        "{}",
        String::from_utf8_lossy(&error)
    );
    let reference = std::process::Command::new(paths::ft_dump())
        .args(["--hint-slot", "16", "10", "native", "light"])
        .arg("--hint-property=cff:no-stem-darkening=0")
        .arg(&path)
        .output()
        .unwrap();
    assert!(reference.status.success());
    assert_eq!(actual, reference.stdout);
}

fn cid_property_sample(program: &[u8]) -> Vec<u8> {
    let mut source = b"%!PS-Adobe-3.0 Resource-CIDFont\n\
/CIDFontName /TestCID def\n/CIDFontType 0 def\n\
/Registry (Adobe) def\n/Ordering (Identity) def\n/Supplement 0 def\n\
/CIDCount 1 def\n/FDBytes 1 def\n/GDBytes 2 def\n/CIDMapOffset 0 def\n\
/FDArray 1 array\n%ADOBeginFontDict\n\
dup 0 10 dict begin\n/FontName /TestCID def\n/FontType 1 def\n\
/FontMatrix [0.001 0 0 0.001 0 0] def\n\
/Private 4 dict begin /lenIV -1 def /BlueValues [100 120] def /StdHW [20] def /StdVW [160] def end\n\
end put\n%ADOEndFontDict\ndef\n"
        .to_vec();
    let end = u16::try_from(6usize.saturating_add(program.len())).unwrap();
    source.extend_from_slice(format!("(Binary) {end} StartData\n").as_bytes());
    source.extend_from_slice(&[0, 0, 6, 0]);
    source.extend_from_slice(&end.to_be_bytes());
    source.extend_from_slice(program);
    source
}

#[test]
fn adr0086_i2_cli_cid_darkening_matches_freetype_slot() {
    let program = [
        139, 248, 136, 13, 239, 189, 1, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 139, 5, 9, 14,
    ];
    let bytes = cid_property_sample(&program);
    let path = std::env::temp_dir().join(format!(
        "sofel-adr0086-cid-darkening-{}.cid",
        std::process::id()
    ));
    std::fs::write(&path, &bytes).unwrap();
    for ppem in [8, 16, 32] {
        for name in ["normal", "light", "mono", "lcd", "lcd-v"] {
            for parameter in [None, Some("0,500,0,500,0,500,0,500")] {
                let size = ppem.to_string();
                let mut args = vec![
                    "--engine",
                    "native",
                    "--ppem",
                    &size,
                    "--glyph",
                    "0",
                    "--target",
                    name,
                    "--hint-property",
                    "t1cid:no-stem-darkening=0",
                ];
                let property = parameter.map(|value| format!("t1cid:darkening-parameters={value}"));
                if let Some(value) = property.as_deref() {
                    args.extend(["--hint-property", value]);
                }
                args.push(path.to_str().unwrap());
                let args = args
                    .into_iter()
                    .map(std::ffi::OsString::from)
                    .collect::<Vec<_>>();
                let (mut actual, mut error) = (Vec::new(), Vec::new());
                assert_eq!(
                    sofel_cli::hint::run(&args, &mut actual, &mut error),
                    0,
                    "ppem {ppem} target {name}: {}",
                    String::from_utf8_lossy(&error)
                );
                let mut reference = std::process::Command::new(paths::ft_dump());
                reference
                    .args(["--hint-slot", &size, "0", "native", name])
                    .arg("--hint-property=t1cid:no-stem-darkening=0");
                if let Some(value) = parameter {
                    reference.arg(format!(
                        "--hint-property=t1cid:darkening-parameters={value}"
                    ));
                }
                let reference = reference.arg(&path).output().unwrap();
                assert!(
                    reference.status.success(),
                    "{}",
                    String::from_utf8_lossy(&reference.stderr)
                );
                assert_eq!(
                    actual, reference.stdout,
                    "ppem {ppem} target {name}, parameters {parameter:?}"
                );
            }
        }
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn adr0086_i4_cli_rejects_invalid_properties_before_loading() {
    let args = [
        "--engine",
        "none",
        "--ppem",
        "16",
        "--glyph",
        "0",
        "--hint-property",
        "type1:darkening-parameters=0,501,0,0,0,0,0,0",
        "/missing/sofel-adr0086-font.pfa",
    ]
    .map(std::ffi::OsString::from);
    let (mut actual, mut error) = (Vec::new(), Vec::new());
    assert_eq!(sofel_cli::hint::run(&args, &mut actual, &mut error), 2);
    assert!(String::from_utf8_lossy(&error).contains("InvalidDarkeningParameters"));
}

#[test]
fn adr0086_i2_cid_replacement_hints_with_darkening_match_freetype() {
    let program = [
        139, 248, 136, 13, 239, 189, 1, 239, 239, 21, 239, 139, 5, 139, 140, 142, 12, 16, 12, 17,
        12, 18, 247, 92, 189, 1, 139, 239, 5, 39, 139, 5, 9, 14,
    ];
    let bytes = cid_property_sample(&program);
    let path = std::env::temp_dir().join(format!(
        "sofel-adr0086-cid-replacement-{}.cid",
        std::process::id()
    ));
    std::fs::write(&path, &bytes).unwrap();
    for ppem in [8, 16, 32] {
        for target in ["normal", "light", "mono", "lcd", "lcd-v"] {
            let size = ppem.to_string();
            let args = [
                "--engine",
                "native",
                "--ppem",
                &size,
                "--glyph",
                "0",
                "--target",
                target,
                "--hint-property",
                "t1cid:no-stem-darkening=0",
                path.to_str().unwrap(),
            ]
            .map(std::ffi::OsString::from);
            let (mut actual, mut error) = (Vec::new(), Vec::new());
            assert_eq!(
                sofel_cli::hint::run(&args, &mut actual, &mut error),
                0,
                "ppem {ppem} target {target}: {}",
                String::from_utf8_lossy(&error)
            );
            let reference = std::process::Command::new(paths::ft_dump())
                .args(["--hint-slot", &size, "0", "native", target])
                .arg("--hint-property=t1cid:no-stem-darkening=0")
                .arg(&path)
                .output()
                .unwrap();
            assert!(
                reference.status.success(),
                "{}",
                String::from_utf8_lossy(&reference.stderr)
            );
            assert_eq!(actual, reference.stdout, "ppem {ppem} target {target}");
        }
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn adr0086_i2_cid_nonunit_matrix_darkening_matches_freetype() {
    let program = [
        139, 248, 136, 13, 239, 189, 1, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 139, 5, 9, 14,
    ];
    let old = b"/FontMatrix [0.001 0 0 0.001 0 0]";
    for (case, new) in [
        b"/FontMatrix [0.002 0 0 0.001 0 0]".as_slice(),
        b"/FontMatrix [0.001 0 0 0.002 0 0]".as_slice(),
        b"/FontMatrix [0.001 0.0005 0 0.001 0 0]".as_slice(),
        b"/FontMatrix [0.001 0 0.0005 0.001 0 0]".as_slice(),
        b"/FontMatrix [0.001 0 0 0.001 0.05 0.02]".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let mut bytes = cid_property_sample(&program);
        let at = bytes
            .windows(old.len())
            .position(|window| window == old)
            .unwrap();
        bytes.splice(at..at + old.len(), new.iter().copied());
        let path = std::env::temp_dir().join(format!(
            "sofel-adr0086-cid-matrix-{case}-{}.cid",
            std::process::id()
        ));
        std::fs::write(&path, &bytes).unwrap();
        for ppem in [8, 16, 32] {
            for target in ["normal", "light", "mono", "lcd", "lcd-v"] {
                let size = ppem.to_string();
                let args = [
                    "--engine",
                    "native",
                    "--ppem",
                    &size,
                    "--glyph",
                    "0",
                    "--target",
                    target,
                    "--hint-property",
                    "t1cid:no-stem-darkening=0",
                    path.to_str().unwrap(),
                ]
                .map(std::ffi::OsString::from);
                let (mut actual, mut error) = (Vec::new(), Vec::new());
                assert_eq!(
                    sofel_cli::hint::run(&args, &mut actual, &mut error),
                    0,
                    "case {case} ppem {ppem} target {target}: {}",
                    String::from_utf8_lossy(&error)
                );
                let reference = std::process::Command::new(paths::ft_dump())
                    .args(["--hint-slot", &size, "0", "native", target])
                    .arg("--hint-property=t1cid:no-stem-darkening=0")
                    .arg(&path)
                    .output()
                    .unwrap();
                assert!(
                    reference.status.success(),
                    "{}",
                    String::from_utf8_lossy(&reference.stderr)
                );
                assert_eq!(
                    actual, reference.stdout,
                    "case {case} ppem {ppem} target {target}"
                );
            }
        }
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn adr0086_i2_type1_real_corpus_darkening_matches_freetype() {
    let path = paths::testdata().join("extra-fonts/fonts/cmr10.pfb");
    let bytes = std::fs::read(&path).unwrap();
    let source = Type1Source::parse_pfb(&bytes, bytes.len().saturating_mul(32)).unwrap();
    let count = Type1Face::new(&source).unwrap().num_glyphs();
    let mut compared = 0usize;
    for name in ["normal", "light", "mono", "lcd", "lcd-v"] {
        for glyph in 0..count {
            let glyph = glyph.to_string();
            let args = [
                "--engine",
                "native",
                "--ppem",
                "16",
                "--glyph",
                &glyph,
                "--target",
                name,
                "--hint-property",
                "type1:no-stem-darkening=0",
            ]
            .into_iter()
            .map(std::ffi::OsString::from)
            .chain(core::iter::once(path.as_os_str().to_owned()))
            .collect::<Vec<_>>();
            let (mut actual, mut error) = (Vec::new(), Vec::new());
            assert_eq!(
                sofel_cli::hint::run(&args, &mut actual, &mut error),
                0,
                "{name} glyph {glyph}: {}",
                String::from_utf8_lossy(&error)
            );
            let reference = std::process::Command::new(paths::ft_dump())
                .args(["--hint-slot", "16", &glyph, "native", name])
                .arg("--hint-property=type1:no-stem-darkening=0")
                .arg(&path)
                .output()
                .unwrap();
            assert!(reference.status.success());
            assert_eq!(actual, reference.stdout, "{name} glyph {glyph}");
            compared = compared.saturating_add(1);
        }
    }
    assert_eq!(compared, count.saturating_mul(5));
}

#[test]
fn adr0086_i2_type1_font_matrix_darkening_matches_freetype() {
    let program = [
        139, 248, 136, 13, 239, 189, 1, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 139, 5, 9, 14,
    ];
    let (source, _) = triangle::with_glyph_program_and_blues_private(
        &program,
        "[100 120]",
        "/StdHW [20] def\n/StdVW [160] def\n",
    );
    let old = b"/FontMatrix [0.001 0 0 0.001 0 0]";
    for (case, new) in [
        b"/FontMatrix [0.002 0 0 0.002 0 0]".as_slice(),
        b"/FontMatrix [0.002 0 0 0.001 0 0]".as_slice(),
        b"/FontMatrix [0.001 0.0005 0 0.001 0 0]".as_slice(),
        b"/FontMatrix [0.001 0 0.0005 0.001 0 0]".as_slice(),
        b"/FontMatrix [0.001 0 0 0.001 0.05 0.02]".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let mut bytes = source.clone();
        let at = bytes
            .windows(old.len())
            .position(|window| window == old)
            .unwrap();
        bytes.splice(at..at + old.len(), new.iter().copied());
        let path = std::env::temp_dir().join(format!(
            "sofel-adr0086-type1-matrix-{case}-{}.pfa",
            std::process::id()
        ));
        std::fs::write(&path, &bytes).unwrap();
        for ppem in [8, 16, 32] {
            for target in ["normal", "light", "mono", "lcd", "lcd-v"] {
                for settings in [
                    None,
                    Some("type1:no-stem-darkening=0"),
                    Some("type1:darkening-parameters=0,500,0,500,0,500,0,500"),
                ] {
                    let size = ppem.to_string();
                    let mut args = vec![
                        "--engine", "native", "--ppem", &size, "--glyph", "1", "--target", target,
                    ];
                    if let Some(setting) = settings {
                        args.extend(["--hint-property", "type1:no-stem-darkening=0"]);
                        if setting.contains("darkening-parameters") {
                            args.extend(["--hint-property", setting]);
                        }
                    }
                    args.push(path.to_str().unwrap());
                    let args = args
                        .into_iter()
                        .map(std::ffi::OsString::from)
                        .collect::<Vec<_>>();
                    let (mut actual, mut error) = (Vec::new(), Vec::new());
                    assert_eq!(
                        sofel_cli::hint::run(&args, &mut actual, &mut error),
                        0,
                        "case {case}: {}",
                        String::from_utf8_lossy(&error)
                    );
                    let mut reference = std::process::Command::new(paths::ft_dump());
                    reference.args(["--hint-slot", &size, "1", "native", target]);
                    if settings.is_some() {
                        reference.arg("--hint-property=type1:no-stem-darkening=0");
                    }
                    if let Some(setting) =
                        settings.filter(|value| value.contains("darkening-parameters"))
                    {
                        reference.arg(format!("--hint-property={setting}"));
                    }
                    let reference = reference.arg(&path).output().unwrap();
                    assert!(
                        reference.status.success(),
                        "FT case {case}: {}",
                        String::from_utf8_lossy(&reference.stderr)
                    );
                    assert_eq!(
                        actual, reference.stdout,
                        "case {case}, ppem {ppem}, target {target}, settings {settings:?}"
                    );
                }
            }
        }
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn adr0086_i2_cid_real_corpus_darkening_matches_freetype_when_available() {
    let Some(root) = std::env::var_os("SOFEL_PS_NATIVE_CORPUS") else {
        return;
    };
    let path = std::path::Path::new(&root).join("HangingS.cid");
    let bytes = std::fs::read(&path).unwrap();
    let count = sofel_font::CidFace::parse(&bytes, bytes.len().saturating_mul(32))
        .unwrap()
        .num_glyphs();
    let mut compared = 0usize;
    for name in ["normal", "light", "mono", "lcd", "lcd-v"] {
        for glyph in 0..count {
            let glyph = glyph.to_string();
            let args = [
                "--engine",
                "native",
                "--ppem",
                "16",
                "--glyph",
                &glyph,
                "--target",
                name,
                "--hint-property",
                "t1cid:no-stem-darkening=0",
            ]
            .into_iter()
            .map(std::ffi::OsString::from)
            .chain(core::iter::once(path.as_os_str().to_owned()))
            .collect::<Vec<_>>();
            let (mut actual, mut error) = (Vec::new(), Vec::new());
            assert_eq!(
                sofel_cli::hint::run(&args, &mut actual, &mut error),
                0,
                "{name} glyph {glyph}: {}",
                String::from_utf8_lossy(&error)
            );
            let reference = std::process::Command::new(paths::ft_dump())
                .args(["--hint-slot", "16", &glyph, "native", name])
                .arg("--hint-property=t1cid:no-stem-darkening=0")
                .arg(&path)
                .output()
                .unwrap();
            assert!(reference.status.success());
            assert_eq!(actual, reference.stdout, "{name} glyph {glyph}");
            compared = compared.saturating_add(1);
        }
    }
    assert_eq!(compared, count.saturating_mul(5));
}

/// `sofel hint` on the `CFF ` table of a real OpenType font saved as a
/// bare CFF file, with each engine and with the `cff` module's stem
/// darkening, against `ft-dump --hint-slot` on the same file.
#[test]
fn adr0064_i1_cli_bare_cff_slots_match_freetype() {
    let data = std::fs::read(paths::testdata().join("extra-fonts/fonts/stix-math.otf")).unwrap();
    let font = sofel_font::Font::new(&data, 0).unwrap();
    let table = font.table(sofel_font::read::Tag::new(b"CFF ")).unwrap();
    let path =
        std::env::temp_dir().join(format!("sofel-adr0064-bare-cff-{}.cff", std::process::id()));
    std::fs::write(&path, table).unwrap();
    for (engine, property) in [
        ("native", None),
        ("native", Some("cff:no-stem-darkening=0")),
        ("none", None),
    ] {
        for glyph in ["0", "10", "500"] {
            let mut args = vec![
                "--engine", engine, "--ppem", "16", "--glyph", glyph, "--target", "light",
            ];
            if let Some(property) = property {
                args.extend(["--hint-property", property]);
            }
            let args = args
                .into_iter()
                .map(std::ffi::OsString::from)
                .chain(core::iter::once(path.as_os_str().to_owned()))
                .collect::<Vec<_>>();
            let (mut actual, mut error) = (Vec::new(), Vec::new());
            assert_eq!(
                sofel_cli::hint::run(&args, &mut actual, &mut error),
                0,
                "{}",
                String::from_utf8_lossy(&error)
            );
            let mut reference = std::process::Command::new(paths::ft_dump());
            reference.args(["--hint-slot", "16", glyph, engine, "light"]);
            if let Some(property) = property {
                reference.arg(format!("--hint-property={property}"));
            }
            let reference = reference.arg(&path).output().unwrap();
            assert!(reference.status.success());
            assert_eq!(
                String::from_utf8_lossy(&actual),
                String::from_utf8_lossy(&reference.stdout),
                "{engine} {property:?} glyph {glyph}"
            );
        }
    }
    std::fs::remove_file(path).unwrap();
}
