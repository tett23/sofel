//! sofel ADR 0109 I4: for the valid fonts that stay `Unsupported`,
//! HarfBuzz 15.1.0 (`hb-dump --subset`) writes no font either, with the
//! same arguments. Also the COLR case that ADR 0109 found to follow
//! HarfBuzz without `Unsupported`. The fonts come from `sofel-subset`'s
//! `tests/support/adr0109_fonts.rs`.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "../../sofel-subset/tests/support/adr0109_fonts.rs"]
mod fonts;

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_conformance::paths;
use sofel_font::Font;
use sofel_read::Tag;
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};

/// Whether `hb-dump --subset` with `args` writes a font for `font`.
fn harfbuzz_writes(font: &[u8], args: &[&str]) -> bool {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("sofel-adr0109-{}-{call}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("input.font");
    let output = dir.join("output.font");
    std::fs::write(&input, font).unwrap();
    let _ = std::fs::remove_file(&output);
    let status = Command::new(paths::hb_dump())
        .arg("--subset")
        .arg(format!("--font-file={}", input.display()))
        .arg(format!("--output-file={}", output.display()))
        .args(args)
        .output()
        .expect("hb-dump runs (tools/hb-dump/build.sh)");
    let written = status.status.success() && Path::new(&output).exists();
    let _ = std::fs::remove_dir_all(&dir);
    written
}

fn unsupported(font: &[u8], input: &Input) -> Option<Tag> {
    match subset(&Font::new(font, 0).unwrap(), input) {
        Err(SubsetError::Unsupported { tag, .. }) => Some(tag),
        _ => None,
    }
}

fn glyphs(ids: &[u32]) -> Input {
    Input::new().map_set(SetKind::Glyphs, |set| ids.iter().for_each(|&g| set.add(g)))
}

#[test]
fn adr0109_i4_cff2_call_operand_from_the_caller() {
    for second in [-107, -106] {
        let font = fonts::cff2_caller_operand(second);
        for (flags, args) in [
            (Flags::DEFAULT, vec!["--gids=1,2"]),
            (Flags::NO_HINTING, vec!["--gids=1,2", "--no-hinting"]),
        ] {
            assert!(!harfbuzz_writes(&font, &args), "{second} {args:?}");
            let input = glyphs(&[1, 2]).with_flags(flags);
            assert_eq!(unsupported(&font, &input), Some(Tag::new(b"CFF2")));
        }
        // Flattening the subroutines needs no renumbering.
        assert!(harfbuzz_writes(&font, &["--gids=1,2", "--desubroutinize"]));
        let input = glyphs(&[1, 2]).with_flags(Flags::DESUBROUTINIZE);
        assert!(subset(&Font::new(&font, 0).unwrap(), &input).is_ok());
    }
}

#[test]
fn base_paint_retained_through_paint_glyph_with_an_unmapped_palette_entry() {
    // Not an `Unsupported` case: both fail, as for other unmapped entries.
    let entry_0 = build::Buf::new().u8(2).u16(0).u16(0x4000).done();
    let font = fonts::colr_font(entry_0, fonts::paint_var_solid(1));
    assert!(!harfbuzz_writes(&font, &["--gids=1"]));
    assert!(subset(&Font::new(&font, 0).unwrap(), &glyphs(&[1])).is_err());
    // With the entry mapped, both drop COLR for the unmapped index.
    let font = fonts::colr_font(fonts::paint_solid(), fonts::paint_var_solid(1));
    assert!(harfbuzz_writes(&font, &["--gids=1"]));
    let output = subset(&Font::new(&font, 0).unwrap(), &glyphs(&[1])).unwrap();
    assert!(
        Font::new(&output, 0)
            .unwrap()
            .table(Tag::new(b"COLR"))
            .is_none()
    );
}

#[test]
fn adr0109_i4_varc_passthrough_without_retained_gids() {
    let path = paths::testdata().join("harfbuzz/test/api/fonts/varc-ac00-ac01.ttf");
    let font = std::fs::read(path).unwrap();
    let passthrough = |input: Input| {
        input.map_set(SetKind::NoSubsetTables, |set| {
            set.add(Tag::new(b"VARC").to_u32())
        })
    };
    assert!(!harfbuzz_writes(
        &font,
        &["--gids=1", "--no-subset-tables=VARC"]
    ));
    assert_eq!(
        unsupported(&font, &passthrough(glyphs(&[1]))),
        Some(Tag::new(b"VARC"))
    );
    assert!(harfbuzz_writes(
        &font,
        &["--gids=1", "--no-subset-tables=VARC", "--retain-gids"]
    ));
    let retained = passthrough(glyphs(&[1]).with_flags(Flags::RETAIN_GIDS));
    assert!(subset(&Font::new(&font, 0).unwrap(), &retained).is_ok());
}

/// HarfBuzz's output for `args`, or `None` when it writes none.
fn harfbuzz_output(font: &[u8], args: &[&str]) -> Option<Vec<u8>> {
    let dir = std::env::temp_dir().join(format!(
        "sofel-adr0109-out-{}-{}",
        std::process::id(),
        args.join("_").replace(['=', '*', ','], "-")
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("input.font");
    let output = dir.join("output.font");
    std::fs::write(&input, font).unwrap();
    let ok = Command::new(paths::hb_dump())
        .arg("--subset")
        .arg(format!("--font-file={}", input.display()))
        .arg(format!("--output-file={}", output.display()))
        .args(args)
        .status()
        .unwrap()
        .success();
    let bytes = ok.then(|| std::fs::read(&output).ok()).flatten();
    let _ = std::fs::remove_dir_all(&dir);
    bytes
}

#[test]
fn adr0109_i3_varc_conditions_and_auxiliary_references() {
    for name in [
        "varc-ac01-conditional.ttf",
        "varc-condition-no-variation-index.ttf",
    ] {
        let path = paths::testdata().join("harfbuzz/test/api/fonts").join(name);
        let font = std::fs::read(path).unwrap();
        let source = Font::new(&font, 0).unwrap();
        for (args, input) in [
            (
                vec!["--gids=*"],
                Input::new().map_set(SetKind::Glyphs, |s| s.invert()),
            ),
            (vec!["--gids=1-2"], glyphs(&[1, 2])),
        ] {
            let expected = harfbuzz_output(&font, &args).expect("HarfBuzz writes a font");
            assert!(
                subset(&source, &input).unwrap() == expected,
                "{name} {args:?}"
            );
        }
    }
}

#[test]
fn harfbuzz_writes_value_conditions_pinned_away_from_the_default() {
    // The input that `sofel-subset` reports as deferred instancing.
    let font = fonts::condition_font(fonts::value_condition(-7, 2));
    assert!(harfbuzz_writes(
        &font,
        &["--gids=1-3", "--instance=wght=500"]
    ));
}
