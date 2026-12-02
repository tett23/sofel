//! The values Golem reads from FreeType, made with the C ABI only
//! (sofel ADR 0103): `golem_font_glyph_metrics` and
//! `golem_test_num_charmaps` against `ft-dump`. Skipped without the test
//! data and `ft-dump` unless `SOFEL_REQUIRE_TESTDATA` is set.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::undocumented_unsafe_blocks,
    clippy::cast_possible_truncation,
    clippy::arithmetic_side_effects
)]

use std::path::{Path, PathBuf};
use std::process::Command;

use sofel_capi::*;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// FreeType's eight metrics of every glyph of face 0, `None` for an error.
fn ft_glyph_metrics(exe: &Path, font: &Path) -> Vec<Option<[i32; 8]>> {
    let out = Command::new(exe)
        .arg("--glyph-metrics")
        .arg(font)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    text.split("end\n")
        .next()
        .unwrap()
        .lines()
        .filter_map(|l| l.strip_prefix("glyph_metrics "))
        .map(|l| {
            let v: Vec<i32> = l.split(' ').map(|w| w.parse().unwrap()).collect();
            (v[1] == 0).then(|| v[2..].try_into().unwrap())
        })
        .collect()
}

/// FreeType's `num_charmaps` of face 0: the `cmap` lines of `ft-dump`.
fn ft_num_charmaps(exe: &Path, font: &Path) -> usize {
    let out = Command::new(exe).arg(font).output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    text.split("end\n")
        .next()
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("cmap "))
        .count()
}

/// Golem's six values from the eight of `FT_Glyph_Metrics`: the
/// advances, then xMin, yMin, xMax and yMax (`golem_font.c`,
/// `load_metrics`).
fn golem(m: [i32; 8]) -> [i32; 6] {
    [m[4], m[7], m[2], m[3] - m[1], m[2] + m[0], m[3]]
}

#[test]
fn adr0103_a1_golem_values_from_the_c_abi() {
    let testdata = std::env::var_os("SOFEL_TESTDATA")
        .map_or_else(|| root().join("target/testdata"), PathBuf::from);
    let exe = std::env::var_os("SOFEL_FT_DUMP")
        .map_or_else(|| root().join("target/ft-dump/ft-dump"), PathBuf::from);
    let fonts_dir = testdata.join("harfbuzz/test/subset/data/fonts");
    if !exe.exists() || !fonts_dir.exists() {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "no test data or ft-dump; run scripts/fetch-testdata.sh and tools/ft-dump/build.sh"
        );
        eprintln!("no test data or ft-dump; skipped");
        return;
    }
    // TrueType, CFF, CID-keyed CFF and a variable font.
    let fonts = [
        "Roboto-Regular.abc.ttf",
        "SourceSansPro-Regular.otf",
        "SourceHanSans-Regular_subset.otf",
        "AdobeVFPrototype.otf",
    ];
    for name in fonts {
        let path = fonts_dir.join(name);
        let bytes = std::fs::read(&path).unwrap();
        let ft = ft_glyph_metrics(&exe, &path);
        let mut error = -99;
        let font = unsafe { sofel_font_create(bytes.as_ptr(), bytes.len(), 0, &mut error) };
        assert_eq!(error, OK, "{name}");
        for (g, values) in ft.iter().enumerate() {
            let mut out = [0i32; 8];
            let status = unsafe {
                sofel_font_ft_glyph_metrics(font, core::ptr::null(), g as u32, out.as_mut_ptr())
            };
            match values {
                Some(v) => {
                    assert_eq!(status, OK, "{name}: glyph {g}");
                    assert_eq!(golem(out), golem(*v), "{name}: glyph {g}");
                }
                None => assert_ne!(status, OK, "{name}: glyph {g}"),
            }
        }
        let mut len = 0usize;
        let status = unsafe { sofel_font_ft_charmaps(font, core::ptr::null_mut(), 0, &mut len) };
        let expected = ft_num_charmaps(&exe, &path);
        let want = if expected == 0 {
            OK
        } else {
            ERROR_BUFFER_TOO_SMALL
        };
        assert_eq!(status, want, "{name}");
        assert_eq!(len, expected, "{name}: num_charmaps");
        unsafe { sofel_font_destroy(font) };
    }
}
