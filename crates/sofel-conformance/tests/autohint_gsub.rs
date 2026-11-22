//! Synthetic GSUB feature coverage for root ADR 0085 I2.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "../../sofel-shape/tests/support/mod.rs"]
mod support;

use sofel_font::Font;
use sofel_outline::AutoHintCache;
use sofel_outline::{HintProperties, Outlines};
use sofel_outline::{HintTarget, Scratch};
use std::process::Command;

#[test]
fn adr0086_i3_gsub_fallback_load_keeps_gsub_style() {
    let path = sofel_conformance::paths::testdata().join("harfbuzz/perf/fonts/Roboto-Regular.ttf");
    let bytes = std::fs::read(&path).unwrap();
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let cjk_script = (0..60)
        .find(|&script| AutoHintCache::default_style_for_script(script) == Some(86))
        .unwrap();
    let properties = HintProperties {
        fallback_script: Some(cjk_script),
        ..HintProperties::default()
    };
    let mut cache = sofel_cli::hint::gsub_cache_with_properties(&outlines, &properties).unwrap();
    let cmap = AutoHintCache::new_with_properties(&outlines, &properties).unwrap();
    let glyph = sofel_font::read::GlyphId(1856);
    assert_ne!(cache.glyph_style(glyph), cmap.glyph_style(glyph));
    let alternate = (0..60)
        .find(|&script| {
            AutoHintCache::default_style_for_script(script).is_some_and(|style| {
                style != 86 && style != cache.glyph_style(glyph).unwrap() & 0x1fff
            })
        })
        .unwrap();
    for script in [cjk_script, alternate, cjk_script] {
        let requested = HintProperties {
            fallback_script: Some(script),
            ..properties
        };
        let mut scratch = Scratch::default();
        let (_, advance) = outlines
            .load_auto_hinted_with_properties(
                glyph,
                14,
                HintTarget::Normal,
                &mut cache,
                &mut scratch,
                &requested,
            )
            .unwrap();
        let mut actual = format!("advance {advance} 0\n");
        for (point, tag) in scratch.points().iter().zip(scratch.point_tags()) {
            actual.push_str(&format!("point {} {} {tag}\n", point.x, point.y));
        }
        for end in scratch.contour_ends() {
            actual.push_str(&format!("end {end}\n"));
        }
        let reference = Command::new(sofel_conformance::paths::ft_dump_hb())
            .args(["--hint-slot", "14", "1856", "auto", "normal"])
            .arg(format!(
                "--hint-property=autofitter:fallback-script={script}"
            ))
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
            "script {script}"
        );
    }
}

#[test]
fn adr0086_i2_gsub_default_script_matches_harfbuzz_reference() {
    let map: Vec<_> = (32..=126)
        .map(|codepoint| (codepoint, u16::try_from(codepoint - 31).unwrap()))
        .collect();
    let source = u16::from(b'A') - 31;
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"liga", vec![0])],
        &[support::lookup(
            1,
            0,
            vec![support::single_subst(&[(source, 100)])],
        )],
    );
    let mut glyphs = vec![Vec::new(); 101];
    glyphs[100] = build::simple_glyph(
        &[&[
            build::Pt::On(0, 0),
            build::Pt::On(0, 700),
            build::Pt::On(500, 700),
            build::Pt::On(500, 0),
        ]],
        false,
        &[],
    );
    let (glyf, loca) = build::glyf_loca(&glyphs, false);
    let bytes = support::font(
        101,
        &map,
        &[500; 101],
        vec![(b"GSUB", gsub), (b"glyf", glyf), (b"loca", loca)],
    );
    let path = std::env::temp_dir().join(format!(
        "sofel-adr0086-default-script-{}.ttf",
        std::process::id()
    ));
    std::fs::write(&path, &bytes).unwrap();
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut observed = Vec::new();
    let mut shared_cache =
        sofel_cli::hint::gsub_cache_with_properties(&outlines, &HintProperties::default()).unwrap();
    for script in [None, Some(9999)] {
        let properties = HintProperties {
            default_script: script,
            ..HintProperties::default()
        };
        let cache = sofel_cli::hint::gsub_cache_with_properties(&outlines, &properties).unwrap();
        let mut command = Command::new(sofel_conformance::paths::ft_dump_hb());
        command.arg("--auto-styles");
        if let Some(script) = script {
            command.arg(format!(
                "--hint-property=autofitter:default-script={script}"
            ));
        }
        let reference = command.arg(&path).output().unwrap();
        assert!(
            reference.status.success(),
            "{}",
            String::from_utf8_lossy(&reference.stderr)
        );
        let expected: Vec<u16> = String::from_utf8(reference.stdout)
            .unwrap()
            .lines()
            .map(|line| {
                line.split_ascii_whitespace()
                    .last()
                    .unwrap()
                    .parse()
                    .unwrap()
            })
            .collect();
        assert_eq!(
            cache.glyph_style(sofel_font::read::GlyphId(100)),
            expected.get(100).copied()
        );
        observed.push(expected[100]);
    }
    assert_ne!(observed[0], observed[1]);
    for script in [None, Some(9999), None] {
        let properties = HintProperties {
            default_script: script,
            ..HintProperties::default()
        };
        for (name, target) in [
            ("normal", HintTarget::Normal),
            ("light", HintTarget::Light),
            ("mono", HintTarget::Mono),
            ("lcd", HintTarget::Lcd),
            ("lcd-v", HintTarget::VerticalLcd),
        ] {
            let mut scratch = Scratch::default();
            let glyph = sofel_font::read::GlyphId(100);
            let (_, advance) = outlines
                .load_auto_hinted_with_properties(
                    glyph,
                    14,
                    target,
                    &mut shared_cache,
                    &mut scratch,
                    &properties,
                )
                .unwrap();
            let mut actual = format!("advance {advance} 0\n");
            for (point, tag) in scratch.points().iter().zip(scratch.point_tags()) {
                actual.push_str(&format!("point {} {} {tag}\n", point.x, point.y));
            }
            for end in scratch.contour_ends() {
                actual.push_str(&format!("end {end}\n"));
            }
            let mut command = Command::new(sofel_conformance::paths::ft_dump_hb());
            command.args(["--hint-slot", "14", "100", "auto", name]);
            if let Some(script) = script {
                command.arg(format!(
                    "--hint-property=autofitter:default-script={script}"
                ));
            }
            let reference = command.arg(&path).output().unwrap();
            assert!(
                reference.status.success(),
                "{}",
                String::from_utf8_lossy(&reference.stderr)
            );
            assert_eq!(
                actual,
                String::from_utf8(reference.stdout).unwrap(),
                "script {script:?}, target {name}"
            );
        }
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn adr0085_i2_synthetic_smcp_sups_subs_and_unreferenced_lookup_match_freetype() {
    let map: Vec<_> = (32..=126)
        .map(|codepoint| (codepoint, u16::try_from(codepoint - 31).unwrap()))
        .collect();
    let source = |character: u8| u16::from(character) - 31;
    let gsub = support::layout(
        &[(b"latn", vec![support::lang(None, &[0, 1, 2])])],
        &[(b"smcp", vec![0]), (b"subs", vec![1]), (b"sups", vec![2])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(source(b'f'), 100)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(source(b'i'), 101)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(source(b'j'), 102)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(source(b'b'), 103)])]),
        ],
    );
    let font_bytes = support::font(
        104,
        &map,
        &[500; 104],
        vec![
            (b"GSUB", gsub),
            (b"glyf", Vec::new()),
            (b"loca", vec![0; 210]),
        ],
    );
    let path = std::env::temp_dir().join(format!(
        "sofel-adr0085-synthetic-{}.ttf",
        std::process::id()
    ));
    std::fs::write(&path, &font_bytes).unwrap();
    let reference = sofel_conformance::paths::ft_dump_hb();
    let output = Command::new(reference)
        .arg("--auto-styles")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let font = Font::new(&font_bytes, 0).unwrap();
    let specs = AutoHintCache::style_specs();
    let requests: Vec<_> = specs
        .iter()
        .map(|style| sofel_shape::AutoHintStyleRequest {
            index: style.index,
            script: style.script,
            ranges: style.ranges,
            nonbase_ranges: style.nonbase_ranges,
            feature: style.feature,
            blue_strings: &style.blue_strings,
            standard: style.standard,
        })
        .collect();
    let actual = sofel_shape::auto_hint_gsub_styles(&font, &requests, 86, 57);
    let expected: Vec<u16> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            line.split_ascii_whitespace()
                .last()
                .unwrap()
                .parse()
                .unwrap()
        })
        .collect();
    assert_eq!(actual, expected);
    let style = |feature: &[u8; 4]| {
        specs
            .iter()
            .find(|style| style.script == *b"Latn" && style.feature == Some(*feature))
            .unwrap()
            .index
    };
    assert_eq!(actual[100] & 0x1fff, style(b"smcp"));
    assert_eq!(actual[101] & 0x1fff, style(b"subs"));
    assert_eq!(actual[102] & 0x1fff, style(b"sups"));
    assert_eq!(actual[103] & 0x1fff, 86);
    for glyph in [100, 101, 102, 103] {
        for target in ["normal", "light", "mono", "lcd", "lcd-v"] {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let args = [
                "--gsub",
                "--ppem",
                "14",
                "--glyph",
                &glyph.to_string(),
                "--target",
                target,
            ]
            .into_iter()
            .map(std::ffi::OsString::from)
            .chain(core::iter::once(path.as_os_str().to_owned()))
            .collect::<Vec<_>>();
            assert_eq!(
                sofel_cli::hint::run(&args, &mut stdout, &mut stderr),
                0,
                "{}",
                String::from_utf8_lossy(&stderr)
            );
            let reference = Command::new(sofel_conformance::paths::ft_dump_hb())
                .args(["--hint-slot", "14", &glyph.to_string(), "auto", target])
                .arg(&path)
                .output()
                .unwrap();
            assert!(
                reference.status.success(),
                "{}",
                String::from_utf8_lossy(&reference.stderr)
            );
            assert_eq!(stdout, reference.stdout, "glyph {glyph} target {target}");
        }
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn adr0085_i1_default_cmap_only_matches_prior_reference() {
    let path = sofel_conformance::paths::testdata().join("extra-fonts/fonts/source-serif.otf");
    for glyph in [109, 547, 1121] {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let args = [
            "--ppem",
            "14",
            "--glyph",
            &glyph.to_string(),
            "--target",
            "normal",
        ]
        .into_iter()
        .map(std::ffi::OsString::from)
        .chain(core::iter::once(path.as_os_str().to_owned()))
        .collect::<Vec<_>>();
        assert_eq!(
            sofel_cli::hint::run(&args, &mut stdout, &mut stderr),
            0,
            "{}",
            String::from_utf8_lossy(&stderr)
        );
        let reference = Command::new(
            std::env::var_os("SOFEL_FT_DUMP").unwrap_or_else(|| "target/ft-dump/ft-dump".into()),
        )
        .args(["--hint-slot", "14", &glyph.to_string(), "auto", "normal"])
        .arg(&path)
        .output()
        .unwrap();
        assert!(reference.status.success());
        assert_eq!(stdout, reference.stdout, "glyph {glyph}");
    }
}

#[test]
fn adr0085_i2_gsub_absent_face_matches_harfbuzz_freetype() {
    let font_bytes = support::font(
        3,
        &[(u32::from(b'A'), 1), (u32::from(b'a'), 2)],
        &[500; 3],
        vec![(b"glyf", Vec::new()), (b"loca", vec![0; 8])],
    );
    let path =
        std::env::temp_dir().join(format!("sofel-adr0085-no-gsub-{}.ttf", std::process::id()));
    std::fs::write(&path, font_bytes).unwrap();
    for glyph in [1, 2] {
        for target in ["normal", "light", "mono", "lcd", "lcd-v"] {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let args = [
                "--gsub",
                "--ppem",
                "14",
                "--glyph",
                &glyph.to_string(),
                "--target",
                target,
            ]
            .into_iter()
            .map(std::ffi::OsString::from)
            .chain(core::iter::once(path.as_os_str().to_owned()))
            .collect::<Vec<_>>();
            assert_eq!(
                sofel_cli::hint::run(&args, &mut stdout, &mut stderr),
                0,
                "{}",
                String::from_utf8_lossy(&stderr)
            );
            let reference = Command::new(sofel_conformance::paths::ft_dump_hb())
                .args(["--hint-slot", "14", &glyph.to_string(), "auto", target])
                .arg(&path)
                .output()
                .unwrap();
            assert!(reference.status.success());
            assert_eq!(stdout, reference.stdout, "glyph {glyph} target {target}");
        }
    }
    std::fs::remove_file(path).unwrap();
}
