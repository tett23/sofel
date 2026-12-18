//! Root ADR 0219: without instancing and without `DESUBROUTINIZE`, CFF2
//! subsetting copies the charstrings with the subroutine-keeping path
//! even when no kept glyph calls a subroutine, so the charstrings of
//! glyphs without calls are copied byte for byte (I1) and the output is
//! HarfBuzz 15.1.0's (I2). With `DESUBROUTINIZE`, a kept glyph whose
//! `blend` takes another `blend`'s result as a delta is `Unsupported`
//! (I3); everything else is unchanged (I4, I5), with and without the
//! preprocessing (I6).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "support/fixture_input.rs"]
mod fixture_input;

use std::path::{Path, PathBuf};

use build::{Cff2Spec, cff2, item_variation_store, otto_font};
use sofel_font::read::Tag;
use sofel_font::{Font, HbCff2};
use sofel_subset::{Flags, Input, Plan, Prepared, SetKind, SubsetError};

const CFF2: Tag = Tag::new(b"CFF2");

/// The reason of I3.
const NESTED_DESUBR: &str = "CFF2 desubroutinized blend has a variable delta";

/// The reason of the partial instancing of root ADR 0115 (I5).
const NESTED_PARTIAL: &str = "CFF2 partially instanced blend has a variable delta";

/// The control charstring: `0 0 rmoveto 100 hlineto 100 vlineto -100
/// hlineto -100 vlineto`, every number in its shortest form.
const CONTROL: &[u8] = &[
    0x8b, 0x8b, 0x15, 0xef, 0x06, 0xef, 0x07, 0x27, 0x06, 0x27, 0x07,
];

/// The control's `0 0 rmoveto` with its first 0 as a `shortint`.
const SHORTINT_0: &[u8] = &[
    0x1c, 0x00, 0x00, 0x8b, 0x15, 0xef, 0x06, 0xef, 0x07, 0x27, 0x06, 0x27, 0x07,
];

/// 107, the largest number of the one-byte form, as a `shortint`.
const SHORTINT_107: &[u8] = &[
    0x1c, 0x00, 0x6b, 0x8b, 0x15, 0xef, 0x06, 0xef, 0x07, 0x27, 0x06, 0x27, 0x07,
];

/// 108, one past the one-byte form, as a `shortint`.
const SHORTINT_108: &[u8] = &[
    0x1c, 0x00, 0x6c, 0x8b, 0x15, 0xef, 0x06, 0xef, 0x07, 0x27, 0x06, 0x27, 0x07,
];

/// The control's first `100 hlineto` with 100.0 as a 16.16 number.
const FIXED_100: &[u8] = &[
    0x8b, 0x8b, 0x15, 0xff, 0x00, 0x64, 0x00, 0x00, 0x06, 0xef, 0x07, 0x27, 0x06, 0x27, 0x07,
];

/// `100 20 0 1 blend 0 30 1 blend hlineto`: the first `blend`'s result is
/// the default of the second (a nested default).
const NESTED_DEFAULT: &[u8] = &[
    0x8b, 0x8b, 0x15, 0xef, 0x9f, 0x8b, 0x8c, 0x10, 0x8b, 0xa9, 0x8c, 0x10, 0x06, 0xef, 0x07, 0x27,
    0x06, 0x27, 0x07,
];

/// `100 0 (10 20 0 1 blend) 1 blend hlineto`: the inner `blend`'s result
/// is the outer's second delta (a nested delta).
const NESTED_DELTA: &[u8] = &[
    0x8b, 0x8b, 0x15, 0xef, 0x8b, 0x95, 0x9f, 0x8b, 0x8c, 0x10, 0x8c, 0x10, 0x06, 0xef, 0x07, 0x27,
    0x06, 0x27, 0x07,
];

/// `0 0 rmoveto 100 0 100 op9 -100 hlineto -100 vlineto`: the reserved
/// operator 9 with three numbers.
const RESERVED_OP: &[u8] = &[
    0x8b, 0x8b, 0x15, 0xef, 0x8b, 0xef, 0x09, 0x27, 0x06, 0x27, 0x07,
];

/// `0 0 hstem` before [`SHORTINT_0`].
const SHORTINT_0_HSTEM: &[u8] = &[
    0x8b, 0x8b, 0x01, 0x1c, 0x00, 0x00, 0x8b, 0x15, 0xef, 0x06, 0xef, 0x07, 0x27, 0x06, 0x27, 0x07,
];

/// The global subroutine of the subroutine rows: `100 hlineto`.
const GSUBR: &[u8] = &[0xef, 0x06];

/// The control with its `100 hlineto` as a call of global subroutine 0
/// (`-107 callgsubr`).
const CALLS_GSUBR: &[u8] = &[
    0x8b, 0x8b, 0x15, 0x20, 0x1d, 0xef, 0x07, 0x27, 0x06, 0x27, 0x07,
];

fn fixed(v: i32) -> [u8; 4] {
    (v * 65536).to_be_bytes()
}

/// An fvar with the axes `wght` and `wdth`, each 0–0–1.
fn fvar() -> Vec<u8> {
    let mut d = vec![0, 1, 0, 0];
    for v in [16u16, 2, 2, 20, 0, 12] {
        d.extend(v.to_be_bytes());
    }
    for tag in [b"wght", b"wdth"] {
        d.extend(*tag);
        d.extend(fixed(0));
        d.extend(fixed(0));
        d.extend(fixed(1));
        d.extend([0, 0, 1, 0]);
    }
    d
}

/// The control font: glyph 0 empty, glyph 1 (`A`) and glyph 2 (`B`) the
/// given charstrings, the global subroutines `gsubrs`, and a Variation
/// Store with two regions (`wght` and `wdth` at their maximum).
fn font(a: &[u8], b: &[u8], gsubrs: &[&[u8]]) -> Vec<u8> {
    let store = item_variation_store(
        2,
        &[
            vec![(0, 16384, 16384), (0, 0, 0)],
            vec![(0, 0, 0), (0, 16384, 16384)],
        ],
        &[vec![0, 1]],
    );
    let spec = Cff2Spec {
        gsubrs: gsubrs.iter().map(|s| s.to_vec()).collect(),
        charstrings: vec![vec![], a.to_vec(), b.to_vec()],
        fds: vec![(vec![], vec![])],
        vstore: Some(store),
        ..Cff2Spec::default()
    };
    otto_font(3, vec![(b"CFF2", cff2(&spec)), (b"fvar", fvar())])
}

fn control() -> Vec<u8> {
    font(CONTROL, CONTROL, &[])
}

fn glyphs(gids: &[u32], flags: Flags) -> Input {
    Input::new()
        .map_set(SetKind::Glyphs, |s| {
            for &g in gids {
                s.add(g);
            }
        })
        .with_flags(flags)
}

/// The result of subsetting with `Plan::new`, after checking that
/// `Plan::with_prepared` gives the same (I6).
fn run(bytes: &[u8], input: &Input) -> Result<Vec<u8>, SubsetError> {
    let font = Font::new(bytes, 0).unwrap();
    let plain = Plan::new(&font, input).and_then(|p| p.execute(&font));
    let prepared = Prepared::new(&font);
    let fast = Plan::with_prepared(&font, &prepared, input).and_then(|p| p.execute(&font));
    assert_eq!(plain, fast, "I6: {input:?}");
    plain
}

/// The charstrings of glyphs `gids` in the CFF2 of `bytes`.
fn charstrings(bytes: &[u8], gids: impl IntoIterator<Item = u32>) -> Vec<Vec<u8>> {
    let font = Font::new(bytes, 0).unwrap();
    let cff2 = HbCff2::new(&font).unwrap();
    gids.into_iter()
        .map(|g| cff2.char_string(g).unwrap_or_default().to_vec())
        .collect()
}

/// I1: every kept glyph's output charstring equals its input charstring.
fn assert_verbatim(input_font: &[u8], output: &[u8], gids: &[u32]) {
    let old = charstrings(input_font, gids.iter().copied());
    let new = charstrings(output, 0..gids.len() as u32);
    assert_eq!(new, old, "I1");
}

fn assert_unsupported(result: Result<Vec<u8>, SubsetError>, reason: &str) {
    match result {
        Err(SubsetError::Unsupported { tag, reason: r }) => {
            assert_eq!(tag, CFF2);
            assert!(r.contains(reason), "{r}");
        }
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

// I1 and I2: no DESUBROUTINIZE, no NO_HINTING, no calls.

#[test]
fn adr0219_i1_i2_notdef_only() {
    let bytes = control();
    fixture_input::export("adr0219-notdef-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[0], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0]);
    assert_eq!(charstrings(&out, [0]), vec![Vec::<u8>::new()]);
    assert_eq!(out, include_bytes!("data/adr0219-notdef-hb15.otf"), "I2");
}

#[test]
fn adr0219_i1_i2_control_is_copied() {
    let bytes = control();
    fixture_input::export("adr0219-control-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 1]);
    assert_eq!(out, include_bytes!("data/adr0219-control-hb15.otf"), "I2");
}

#[test]
fn adr0219_i1_i2_shortint_zero_is_copied() {
    let bytes = font(SHORTINT_0, CONTROL, &[]);
    fixture_input::export("adr0219-shortint-0-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 1]);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-shortint-0-hb15.otf"),
        "I2"
    );
}

#[test]
fn adr0219_i1_i2_shortint_107_is_copied() {
    let bytes = font(SHORTINT_107, CONTROL, &[]);
    fixture_input::export("adr0219-shortint-107-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 1]);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-shortint-107-hb15.otf"),
        "I2"
    );
}

#[test]
fn adr0219_i1_i2_shortint_108_is_copied() {
    let bytes = font(SHORTINT_108, CONTROL, &[]);
    fixture_input::export("adr0219-shortint-108-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 1]);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-shortint-108-hb15.otf"),
        "I2"
    );
}

#[test]
fn adr0219_i1_i2_fixed_number_is_copied() {
    let bytes = font(FIXED_100, CONTROL, &[]);
    fixture_input::export("adr0219-fixed-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 1]);
    assert_eq!(out, include_bytes!("data/adr0219-fixed-hb15.otf"), "I2");
}

#[test]
fn adr0219_i1_i2_nested_default_is_copied() {
    let bytes = font(NESTED_DEFAULT, CONTROL, &[]);
    fixture_input::export("adr0219-nested-default-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 1]);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-nested-default-hb15.otf"),
        "I2"
    );
}

#[test]
fn adr0219_i1_i2_nested_delta_is_copied() {
    let bytes = font(CONTROL, NESTED_DELTA, &[]);
    fixture_input::export("adr0219-nested-delta-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[2], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 2]);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-nested-delta-hb15.otf"),
        "I2"
    );
}

#[test]
fn adr0219_i1_i2_reserved_operator_is_copied() {
    let bytes = font(RESERVED_OP, CONTROL, &[]);
    fixture_input::export("adr0219-reserved-op-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 1]);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-reserved-op-hb15.otf"),
        "I2"
    );
}

#[test]
fn adr0219_i2_no_hinting_drops_only_the_hints() {
    let bytes = font(SHORTINT_0_HSTEM, CONTROL, &[]);
    fixture_input::export("adr0219-hstem-no-hinting-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::NO_HINTING)).unwrap();
    // `0 0 hstem` goes; the rest, `shortint` included, stays.
    assert_eq!(charstrings(&out, [1]), vec![SHORTINT_0.to_vec()]);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-hstem-no-hinting-hb15.otf"),
        "I2"
    );
}

#[test]
fn adr0219_i1_i2_uncalled_global_subroutine_is_dropped() {
    let bytes = font(CONTROL, CONTROL, &[GSUBR]);
    fixture_input::export("adr0219-uncalled-gsubr-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 1]);
    let font = Font::new(&out, 0).unwrap();
    assert_eq!(HbCff2::new(&font).unwrap().global_subrs().len(), 0);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-uncalled-gsubr-hb15.otf"),
        "I2"
    );
}

// I2 and I5: a kept glyph calls a subroutine (the keeping path before
// this ADR too).

#[test]
fn adr0219_i2_i5_called_global_subroutine_is_unchanged() {
    let bytes = font(CALLS_GSUBR, CONTROL, &[GSUBR]);
    fixture_input::export("adr0219-called-gsubr-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DEFAULT)).unwrap();
    assert_verbatim(&bytes, &out, &[0, 1]);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-called-gsubr-hb15.otf"),
        "I2, I5"
    );
}

// I3: DESUBROUTINIZE and a kept nested delta.

#[test]
fn adr0219_i3_desubroutinize_nested_delta_is_unsupported() {
    let bytes = font(CONTROL, NESTED_DELTA, &[]);
    assert_unsupported(
        run(&bytes, &glyphs(&[2], Flags::DESUBROUTINIZE)),
        NESTED_DESUBR,
    );
}

#[test]
fn adr0219_i3_desubroutinize_nested_delta_with_no_hinting_is_unsupported() {
    let bytes = font(CONTROL, NESTED_DELTA, &[]);
    assert_unsupported(
        run(
            &bytes,
            &glyphs(&[1, 2], Flags::DESUBROUTINIZE | Flags::NO_HINTING),
        ),
        NESTED_DESUBR,
    );
}

// I4: DESUBROUTINIZE without a kept nested delta: the output before
// this ADR, which is also HarfBuzz's.

#[test]
fn adr0219_i4_desubroutinize_without_kept_nested_delta_is_unchanged() {
    let bytes = font(CONTROL, NESTED_DELTA, &[]);
    fixture_input::export("adr0219-nested-delta-keep-a-desubr-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DESUBROUTINIZE)).unwrap();
    assert_eq!(
        out,
        include_bytes!("data/adr0219-nested-delta-keep-a-desubr-hb15.otf"),
        "I4"
    );
}

#[test]
fn adr0219_i4_desubroutinize_nested_default_is_unchanged() {
    let bytes = font(NESTED_DEFAULT, CONTROL, &[]);
    fixture_input::export("adr0219-nested-default-desubr-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DESUBROUTINIZE)).unwrap();
    assert_eq!(
        out,
        include_bytes!("data/adr0219-nested-default-desubr-hb15.otf"),
        "I4"
    );
}

#[test]
fn adr0219_i4_desubroutinize_reencodes_shortint_zero() {
    let bytes = font(SHORTINT_0, CONTROL, &[]);
    fixture_input::export("adr0219-shortint-0-desubr-hb15.otf", &bytes).unwrap();
    let out = run(&bytes, &glyphs(&[1], Flags::DESUBROUTINIZE)).unwrap();
    assert_eq!(charstrings(&out, [1]), vec![CONTROL.to_vec()]);
    assert_eq!(
        out,
        include_bytes!("data/adr0219-shortint-0-desubr-hb15.otf"),
        "I4"
    );
}

// I5: instancing is unchanged.

#[test]
fn adr0219_i5_all_axes_pinned_nested_delta_is_unchanged() {
    let bytes = font(CONTROL, NESTED_DELTA, &[]);
    fixture_input::export("adr0219-nested-delta-pin-all-hb15.otf", &bytes).unwrap();
    let font = Font::new(&bytes, 0).unwrap();
    let input = glyphs(&[2], Flags::DEFAULT)
        .with_all_axes_pinned_to_default(&font)
        .unwrap();
    let out = run(&bytes, &input).unwrap();
    assert_eq!(
        out,
        include_bytes!("data/adr0219-nested-delta-pin-all-hb15.otf"),
        "I5"
    );
}

#[test]
fn adr0219_i5_partial_instancing_nested_delta_is_unchanged() {
    let bytes = font(CONTROL, NESTED_DELTA, &[]);
    let font = Font::new(&bytes, 0).unwrap();
    let input = glyphs(&[2], Flags::DEFAULT)
        .with_axis_pinned(Tag::new(b"wght"), 0.25, &font)
        .unwrap();
    assert_unsupported(run(&bytes, &input), NESTED_PARTIAL);
}

// The fuzz inputs of root ADR 0205. Both are HarfBuzz test fonts (one of
// them changed in 12 bytes) whose licence is not confirmed (root ADR
// 0002, ADR 0088), so they are not committed: the tests rebuild them
// from the pinned HarfBuzz checkout of scripts/fetch-testdata.sh and
// compare with `hb-dump --subset` when it is built
// (tests/fuzz-inputs/README.md).

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn testdata_font(name: &str) -> Option<Vec<u8>> {
    let testdata = std::env::var_os("SOFEL_TESTDATA")
        .map_or_else(|| root().join("target/testdata"), PathBuf::from);
    let path = testdata.join("harfbuzz/test/api/fonts").join(name);
    match std::fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(_) => {
            assert!(
                std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                "missing {}; run scripts/fetch-testdata.sh",
                path.display()
            );
            eprintln!("missing {}; skipped", path.display());
            None
        }
    }
}

/// The 12 bytes in which the font of
/// `crash-1e107c55f87b9e6d596a7b580539166ba1bd8f28` (without its first
/// six bytes) differs from HarfBuzz's
/// `AdobeVFPrototype-Subset.otf`: offset and the fuzz input's byte.
const RESERVED_PATCH: [(usize, u8); 12] = [
    (258, 0x08),
    (922, 0x07),
    (5068, 0x09),
    (6174, 0x30),
    (6985, 0x01),
    (6987, 0x02),
    (6988, 0x8a),
    (6989, 0x2b),
    (6990, 0xfb),
    (6991, 0xf2),
    (6992, 0x30),
    (7045, 0x39),
];

/// The font of `crash-1e107c55…`: a charstring of glyph `dollar` ends with
/// thirteen numbers and the reserved operator 9.
fn fuzz_reserved_operator() -> Option<Vec<u8>> {
    let mut bytes = testdata_font("AdobeVFPrototype-Subset.otf")?;
    for (at, byte) in RESERVED_PATCH {
        bytes[at] = byte;
    }
    Some(bytes)
}

/// The font of `crash-4905084250fd08fdf25ce6ffdb6171056c77ffd5` without
/// its first six bytes: HarfBuzz's `cff2-nested-delta.otf`, byte for byte.
fn fuzz_nested_delta() -> Option<Vec<u8>> {
    testdata_font("cff2-nested-delta.otf")
}

/// The request of `diff_subset` for the six bytes `00 00 00 00 7f 5f`
/// with `flags`: glyphs 0 to 127 and U+0020 to U+007F.
fn fuzz_input(flags: Flags) -> Input {
    Input::new()
        .with_flags(flags)
        .map_set(SetKind::Glyphs, |s| s.add_range(0, 127))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x7f))
}

/// `hb-dump --subset`'s output for `font` with [`fuzz_input`]'s request
/// and no flags, or `None` without hb-dump.
fn hb_subset(font: &[u8]) -> Option<Option<Vec<u8>>> {
    let hb_dump = std::env::var_os("SOFEL_HB_DUMP")
        .map_or_else(|| root().join("target/hb-dump/hb-dump"), PathBuf::from);
    if !hb_dump.exists() {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_HB_DUMP").is_none(),
            "missing {}; run tools/hb-dump/build.sh",
            hb_dump.display()
        );
        eprintln!("no hb-dump; not compared with HarfBuzz");
        return None;
    }
    let dir = std::env::temp_dir().join(format!(
        "sofel-adr0219-{}-{}",
        std::process::id(),
        font.len()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.otf");
    let output = dir.join("out.otf");
    std::fs::write(&input, font).unwrap();
    let status = std::process::Command::new(&hb_dump)
        .arg("--subset")
        .arg(format!("--font-file={}", input.display()))
        .arg(format!("--output-file={}", output.display()))
        .arg("--gids=0-127")
        .arg("--unicodes=20-7f")
        .status()
        .unwrap();
    let result = status.success().then(|| std::fs::read(&output).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    Some(result)
}

#[test]
fn adr0219_i2_fuzz_reserved_operator_matches_harfbuzz() {
    let Some(bytes) = fuzz_reserved_operator() else {
        return;
    };
    let out = run(&bytes, &fuzz_input(Flags::DEFAULT)).unwrap();
    // The 14 bytes of thirteen numbers and operator 9 stay in `dollar`.
    let tail = [
        0x36, 0xba, 0xac, 0xba, 0x88, 0x8d, 0x8e, 0x80, 0x8b, 0x90, 0x88, 0x86, 0x8d, 0x09,
    ];
    let font = Font::new(&out, 0).unwrap();
    let cff2 = HbCff2::new(&font).unwrap();
    assert!(
        (0..cff2.num_glyphs())
            .filter_map(|g| cff2.char_string(g))
            .any(|cs| cs.windows(tail.len()).any(|w| w == tail)),
        "operator 9 dropped"
    );
    if let Some(hb) = hb_subset(&bytes) {
        assert_eq!(Some(out), hb, "I2");
    }
}

#[test]
fn adr0219_i1_i2_fuzz_nested_delta_matches_harfbuzz() {
    let Some(bytes) = fuzz_nested_delta() else {
        return;
    };
    let font = Font::new(&bytes, 0).unwrap();
    let input = fuzz_input(Flags::DEFAULT);
    let plan = Plan::new(&font, &input).unwrap();
    let kept: Vec<u32> = plan
        .new_to_old_glyphs()
        .iter()
        .map(|&(_, old)| old)
        .collect();
    let out = run(&bytes, &input).unwrap();
    assert_verbatim(&bytes, &out, &kept);
    if let Some(hb) = hb_subset(&bytes) {
        assert_eq!(Some(out), hb, "I2");
    }
}

#[test]
fn adr0219_i3_fuzz_nested_delta_desubroutinize_is_unsupported() {
    let Some(bytes) = fuzz_nested_delta() else {
        return;
    };
    assert_unsupported(
        run(&bytes, &fuzz_input(Flags::DESUBROUTINIZE)),
        NESTED_DESUBR,
    );
}
