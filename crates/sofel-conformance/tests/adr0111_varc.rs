//! sofel ADR 0111 I2 and I3: HarfBuzz's `varc-coverage-longer.ttf`, whose
//! VARC Coverage lists gid 10 without a glyph record. Keeping gid 10
//! (through gid 9's component, or every glyph) is `Malformed` (I2); the
//! U+AC00 subset of HarfBuzz's API test never reaches gid 10 and gives
//! `hb-dump --subset`'s bytes (I3).

#![allow(clippy::all, clippy::unwrap_used, clippy::expect_used)]

use std::process::Command;

use sofel_conformance::paths;
use sofel_font::Font;
use sofel_read::Tag;
use sofel_subset::{Input, SetKind, SubsetError, subset};

fn font_path() -> std::path::PathBuf {
    paths::testdata().join("harfbuzz/test/api/fonts/varc-coverage-longer.ttf")
}

fn glyphs(ids: impl IntoIterator<Item = u32>) -> Input {
    Input::new().map_set(SetKind::Glyphs, |set| {
        ids.into_iter().for_each(|g| set.add(g))
    })
}

#[test]
fn adr0111_i2_varc_glyph_without_record_is_malformed() {
    let data = std::fs::read(font_path()).unwrap();
    let font = Font::new(&data, 0).unwrap();
    let malformed = Err(SubsetError::Malformed {
        tag: Tag::new(b"VARC"),
    });
    assert_eq!(subset(&font, &glyphs([9])), malformed, "--gids=9");
    assert_eq!(
        subset(&font, &glyphs(0..font.num_glyphs())),
        malformed,
        "every glyph"
    );
}

#[test]
fn adr0111_i3_varc_without_the_missing_record_matches_harfbuzz() {
    let path = font_path();
    let data = std::fs::read(&path).unwrap();
    let font = Font::new(&data, 0).unwrap();
    let input = Input::new().map_set(SetKind::Unicodes, |set| set.add(0xAC00));
    let ours = subset(&font, &input).unwrap();
    let reference = std::env::temp_dir().join(format!("sofel-adr0111-{}.ttf", std::process::id()));
    let output = Command::new(paths::hb_dump())
        .arg("--subset")
        .arg(format!("--font-file={}", path.display()))
        .arg("--unicodes=AC00")
        .arg(format!("--output-file={}", reference.display()))
        .output()
        .expect("hb-dump runs (tools/hb-dump/build.sh)");
    assert!(output.status.success());
    let expected = std::fs::read(&reference).unwrap();
    let _ = std::fs::remove_file(&reference);
    assert!(
        ours == expected,
        "differs from hb-dump --subset --unicodes=AC00"
    );
}
