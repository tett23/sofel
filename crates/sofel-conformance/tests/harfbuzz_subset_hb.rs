//! sofel's subsetting against HarfBuzz's for inputs without an expected
//! file in HarfBuzz's tests (ADR 0022, 突き合わせ): `hb-dump --subset`
//! writes what `hb_subset_or_fail` gives for `hb-subset` arguments, and
//! sofel's output for the same arguments (through `sofel_cli::subset`)
//! must be the same bytes, or both must fail.
//!
//! - `hb-dump/golem/<font>:keep`: Golem's usage (ADR 0022, Golem) on every
//!   font of `test/subset/data/fonts/`: the glyphs that the characters of
//!   HarfBuzz's `perf/texts/ja-runs.txt` and `en-paragraph.txt` map to,
//!   glyph 1 and the last glyph, with `--retain-gids`.
//! - `hb-dump/golem/<font>:pin`: the same with every axis pinned to its
//!   default (`--instance=*=drop`), for the fonts with an `fvar` table
//!   (HarfBuzz refuses to pin a font without axes).
//! - `hb-dump/golem/<font>:pin-downgrade`: the same with
//!   `--downgrade-cff2`, for the fonts with a `CFF2` table.
//! - `hb-dump/golem/<font>:keep+prepared` and `:pin+prepared`: the same
//!   with `--preprocess` (`hb_subset_preprocess` in HarfBuzz,
//!   `sofel_subset::Prepared` in sofel). sofel's output must also equal
//!   its own output without `--preprocess` (ADR 0111 I1).
//! - `hb-dump/cff2/<font>:desubroutinize`: keep a CFF2 VariationStore and
//!   blends while flattening subroutines in three variable fonts.
//! - `hb-dump/cff2/<font>:keep`: retain variations in a CFF2 font without
//!   global or local subroutines.
//! - `hb-dump/glyphs/<font>`: glyphs by name (`--glyphs`, ADR 0022 stage
//!   12) on every font with glyph names: up to 24 named glyphs spread
//!   over the font, `gid1` and `uni0041`, then the second name's glyph
//!   removed by id and added back by name, with `--retain-gids`.
//! - `hb-dump/repack/<tests file>`: the repacking tests of
//!   `test/subset/data/repack_tests/` with `run-repack-tests.py`'s
//!   arguments.
//! - `hb-dump/instance/<font>:<axes>` (sofel ADR 0115, 全数の照合; its own
//!   test): every font with an `fvar` table under the test data, all
//!   glyphs (`--gids=*`), with each of four axis specifications
//!   (`--instance`), the same pair once. Where HarfBuzz writes no font,
//!   sofel must fail with `Unsupported` or `Malformed`.
//!
//! Expected failures are listed with their reasons in
//! `conformance/expected-failures-subset-hb.txt`. With
//! `SOFEL_SUBSET_HB_REPORT=<file>` the test writes the details of every
//! difference there.

#![allow(
    clippy::all,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::path::Path;
use std::process::Command;

use sofel_conformance::{expect, fonts, paths, subset};
use sofel_font::Font;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Diagnostic, Severity, Tag, validate};

fn data() -> std::path::PathBuf {
    paths::testdata().join("harfbuzz/test/subset/data")
}

/// HarfBuzz's output for `args`, or why it failed.
fn harfbuzz(exe: &Path, args: &[String], out: &Path) -> Result<Vec<u8>, String> {
    let _ = std::fs::remove_file(out);
    let r = Command::new(exe)
        .arg("--subset")
        .args(args)
        .arg(format!("--output-file={}", out.display()))
        .output()
        .map_err(|e| e.to_string())?;
    if !r.status.success() {
        return Err(format!(
            "hb-dump exited with {}: {}",
            r.status,
            String::from_utf8_lossy(&r.stderr).trim()
        ));
    }
    std::fs::read(out).map_err(|e| e.to_string())
}

/// The `--glyphs` arguments of `hb-dump/glyphs/<font>`, or `None` for a
/// font with fewer than two named glyphs.
fn glyph_name_args(path: &Path, font: &Font<'_>) -> Option<Vec<String>> {
    let mut buf = vec![0u32; font.glyph_names_len()];
    let names = font.glyph_names(&mut buf)?;
    let n = font.num_glyphs();
    let step = (n / 24).max(1) as usize;
    let named: Vec<(u32, String)> = (1..n)
        .step_by(step)
        .filter_map(|g| {
            let s = names.glyph_name(sofel_read::GlyphId(g))?;
            let s = std::str::from_utf8(s).ok()?;
            // Names with the option's separators cannot be given.
            (!s.is_empty() && !s.contains([' ', ',']) && s.is_ascii()).then(|| (g, s.to_string()))
        })
        .collect();
    let [(_, _), (second_gid, second), ..] = named.as_slice() else {
        return None;
    };
    let mut list: Vec<String> = named.iter().map(|(_, s)| s.clone()).collect();
    list.push("gid1".to_string());
    if font.nominal_glyph_raw(0x41).is_some() {
        list.push("uni0041".to_string());
    }
    Some(vec![
        format!("--font-file={}", path.display()),
        format!("--glyphs={}", list.join(",")),
        format!("--gids-={second_gid}"),
        format!("--glyphs+={second}"),
        "--retain-gids".to_string(),
    ])
}

/// Whether sofel and HarfBuzz agree, with the details when not.
fn compare(ours: &Result<Vec<u8>, String>, theirs: &Result<Vec<u8>, String>) -> Option<String> {
    match (ours, theirs) {
        (Ok(o), Ok(t)) if o == t => None,
        (Ok(o), Ok(t)) => Some(subset::diff(t, o)),
        (Err(_), Err(_)) => None,
        (Err(e), Ok(_)) => Some(format!("sofel failed: {e}")),
        (Ok(_), Err(e)) => Some(format!("sofel succeeded, HarfBuzz failed: {e}")),
    }
}

/// The `hb-dump/golem/` and `hb-dump/glyphs/` cases: (id, arguments).
fn golem_cases() -> Vec<(String, Vec<String>)> {
    let mut cases: Vec<(String, Vec<String>)> = Vec::new();
    let texts: Vec<String> = subset::GOLEM_TEXTS
        .iter()
        .map(|t| std::fs::read_to_string(paths::testdata().join(t)).unwrap())
        .collect();
    for path in subset::fonts(&data()).unwrap() {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(&path).unwrap();
        // A font sofel cannot open gets an empty glyph set; the arguments
        // are still compared (both must fail).
        let (glyphs, variable, cff2) = match Font::new(&bytes, 0) {
            Ok(font) => (
                subset::golem_glyphs(&font, &texts),
                font.table(Tag::new(b"fvar")).is_some(),
                font.table(Tag::new(b"CFF2")).is_some(),
            ),
            Err(_) => (vec![1], false, false),
        };
        if let Some(args) = Font::new(&bytes, 0)
            .ok()
            .and_then(|font| glyph_name_args(&path, &font))
        {
            cases.push((format!("hb-dump/glyphs/{name}"), args));
        }
        for pin in [false, true].into_iter().filter(|&p| !p || variable) {
            let kind = if pin { "pin" } else { "keep" };
            let args = subset::golem_args(&path, &glyphs, pin);
            let mut preprocessed = args.clone();
            preprocessed.push("--preprocess".to_string());
            cases.push((format!("hb-dump/golem/{name}:{kind}"), args));
            cases.push((
                format!("hb-dump/golem/{name}:{kind}+prepared"),
                preprocessed,
            ));
        }
        if variable && cff2 {
            let mut args = subset::golem_args(&path, &glyphs, true);
            args.push("--downgrade-cff2".to_string());
            cases.push((format!("hb-dump/golem/{name}:pin-downgrade"), args));
        }
    }
    cases
}

#[test]
fn subsetting_agrees_with_harfbuzz() {
    let exe = paths::hb_dump();
    paths::require(&exe, "hb-dump").unwrap_or_else(|e| panic!("{e}"));
    paths::require(&data(), "HarfBuzz test data").unwrap_or_else(|e| panic!("{e}"));
    let dir = std::env::temp_dir().join(format!("sofel-subset-hb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("out");

    // (id, arguments)
    let mut cases: Vec<(String, Vec<String>)> = Vec::new();
    // Keep checking the pinned library when a saved upstream fixture differs.
    for case in subset::all_cases(&data())
        .unwrap()
        .into_iter()
        .filter(|case| {
            case.suite == "glyf_partial_instancing_iup"
                && case.instance == "wght=200:300:500,wdth=80:90"
        })
    {
        let args = case.args().unwrap();
        for prepared in [false, true] {
            let mut args = args.clone();
            if prepared {
                args.push("--preprocess".into());
            }
            let reference_args: Vec<_> = args
                .iter()
                .map(|arg| {
                    arg.strip_prefix("--instance=")
                        .map_or_else(|| arg.clone(), |range| format!("--variations={range}"))
                })
                .collect();
            let expected = harfbuzz(&exe, &reference_args, &out).unwrap();
            let actual = subset::run_sofel(&args).unwrap();
            assert!(
                actual == expected,
                "{} prepared={prepared}: {}",
                case.id(),
                subset::diff(&expected, &actual)
            );
        }
    }

    cases.extend(golem_cases());
    for font in [
        "AdobeVFPrototype.otf",
        "AdobeVFPrototype_vsindex.otf",
        "Cantarell-VF-ABC.otf",
    ] {
        let path = data().join("fonts").join(font);
        cases.push((
            format!("hb-dump/cff2/{font}:desubroutinize"),
            vec![
                format!("--font-file={}", path.display()),
                "--gids=0-3".to_string(),
                "--desubroutinize".to_string(),
                "--drop-tables+=GDEF,HVAR,VVAR".to_string(),
            ],
        ));
    }
    let no_subrs =
        paths::testdata().join("harfbuzz/test/api/fonts/AdobeVFPrototype.ac.nosubrs.otf");
    cases.push((
        "hb-dump/cff2/AdobeVFPrototype.ac.nosubrs.otf:keep".to_string(),
        vec![
            format!("--font-file={}", no_subrs.display()),
            "--gids=0-2".to_string(),
            "--drop-tables+=GDEF,HVAR,VVAR".to_string(),
        ],
    ));
    for case in subset::repack_cases(&data()).unwrap() {
        cases.push((format!("hb-dump/repack/{}", case.name), case.args()));
    }

    let mut results = Vec::new();
    let mut detail = Vec::new();
    let mut both_failed = 0;
    for (id, args) in &cases {
        let theirs = harfbuzz(&exe, args, &out);
        let ours = subset::run_sofel(args);
        if ours.is_err() && theirs.is_err() {
            both_failed += 1;
        }
        let problem = compare(&ours, &theirs);
        if let Some(p) = &problem {
            detail.push(format!("{id}: {p}"));
        }
        results.push((id.clone(), problem.is_none()));
    }
    let _ = std::fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|r| r.1).count();
    eprintln!(
        "subset vs hb-dump: {passed} of {} agree ({both_failed} where both fail)",
        results.len()
    );
    if let Ok(path) = std::env::var("SOFEL_SUBSET_HB_REPORT") {
        std::fs::write(path, detail.join("\n")).unwrap();
    }
    let problems = expect::judge(
        results.iter().map(|(i, p)| (i.as_str(), *p)),
        &expected_failures(|id| !id.starts_with(INSTANCE)),
    );
    assert!(
        problems.is_empty(),
        "{}",
        expect::report(&problems, "expected-failures-subset-hb.txt")
    );
}

/// The prefix of the case identifiers of the full instancing sweep.
const INSTANCE: &str = "hb-dump/instance/";

/// The expected failures of `expected-failures-subset-hb.txt` whose
/// identifiers `keep` accepts.
fn expected_failures(keep: impl Fn(&str) -> bool) -> std::collections::BTreeSet<String> {
    let list = paths::conformance_file("expected-failures-subset-hb.txt");
    expect::parse(&std::fs::read_to_string(&list).unwrap_or_default())
        .into_iter()
        .filter(|id| keep(id))
        .collect()
}

/// A number of an `--instance` specification: the `Fixed` value of the
/// `fvar` table in its shortest exact decimal form.
fn axis_value(v: f64) -> String {
    format!("{v}")
}

/// The axis specifications of sofel ADR 0115 (全数の照合) for a font's axes,
/// in `fvar` order, each once (tags without their padding spaces, which
/// `hb_tag_from_string` puts back): the first axis pinned to its maximum; the
/// first axis limited to its minimum through its default; every axis
/// pinned to its maximum; with two axes or more, the first axis pinned to
/// its minimum and the second limited to its default through its maximum.
fn instance_specs(axes: &[fonts::FvarAxis]) -> Vec<String> {
    let [first, rest @ ..] = axes else {
        return Vec::new();
    };
    let mut specs = vec![
        format!("{}={}", first.tag.trim_end(), axis_value(first.max)),
        format!(
            "{}={}:{}",
            first.tag.trim_end(),
            axis_value(first.min),
            axis_value(first.default)
        ),
        axes.iter()
            .map(|a| format!("{}={}", a.tag.trim_end(), axis_value(a.max)))
            .collect::<Vec<_>>()
            .join(","),
    ];
    if let [second, ..] = rest {
        specs.push(format!(
            "{}={},{}={}:{}",
            first.tag.trim_end(),
            axis_value(first.min),
            second.tag.trim_end(),
            axis_value(second.default),
            axis_value(second.max)
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    specs.retain(|s| seen.insert(s.clone()));
    specs
}

/// Whether sofel agrees with HarfBuzz on an instancing case (sofel ADR
/// 0115 I1, I2), with the details when not.
fn compare_instance(
    ours: &Result<Vec<u8>, subset::Failure>,
    theirs: &Result<Vec<u8>, String>,
) -> Option<String> {
    use sofel_subset::SubsetError;
    match (ours, theirs) {
        (Ok(o), Ok(t)) if o == t => None,
        (Ok(o), Ok(t)) => Some(subset::diff(t, o)),
        (
            Err(subset::Failure::Subset(
                SubsetError::Unsupported { .. } | SubsetError::Malformed { .. },
            )),
            Err(_),
        ) => None,
        (Err(e), Err(h)) => Some(format!(
            "both failed, sofel not with Unsupported or Malformed: {e}; HarfBuzz: {h}"
        )),
        (Err(e), Ok(_)) => Some(format!("sofel failed: {e}")),
        (Ok(_), Err(e)) => Some(format!("sofel succeeded, HarfBuzz failed: {e}")),
    }
}

#[test]
fn adr0115_i1_amstelvar_avar2_pins_agree_with_harfbuzz() {
    let exe = paths::hb_dump();
    let font = paths::testdata().join("extra-fonts/fonts/amstelvar.ttf");
    let out = std::env::temp_dir().join(format!("sofel-amstelvar-{}.ttf", std::process::id()));
    for spec in ["opsz=144", "opsz=8,wght=400:1000"] {
        let args = [
            format!("--font-file={}", font.display()),
            "--gids=*".to_string(),
            format!("--instance={spec}"),
        ];
        let theirs = harfbuzz(&exe, &args, &out);
        let _ = std::fs::remove_file(&out);
        assert!(theirs.is_ok(), "{spec}: {theirs:?}");
        let ours = subset::run_sofel_detailed(&args);
        if let Some(problem) = compare_instance(&ours, &theirs) {
            panic!("{spec}: {problem}");
        }
    }
}

#[test]
fn adr0115_i1_stat_does_not_block_an_unrelated_varc_axis_pin() {
    #[rustfmt::skip]
    let stat = [
        0, 1, 0, 1, 0, 8, 0, 1, 0, 0, 0, 20, 0, 2, 0, 0, 0, 28, 0, 2,
        b'D', b'U', b'M', b'Y', 1, 0, 0, 0,
        0, 4, 0, 16,
        // Format 1 axis values for DUMY=0 and DUMY=1.
        0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0,
        0, 1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0,
    ];
    assert_instanced_variant(
        "stat",
        "varc-unrelated-axis.ttf",
        &[(Tag::new(b"STAT"), &stat)],
        "--unicodes=U+AC01",
        "DUMY=1",
    );
}

#[test]
fn adr0115_i1_cff2_and_varc_allow_an_unrelated_axis_range() {
    #[rustfmt::skip]
    let fvar = [
        0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8,
        // TEST ranges from -1 to 1 and defaults to 0.
        b'T', b'E', b'S', b'T', 255, 255, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0,
    ];
    #[rustfmt::skip]
    let avar = [
        // avar 2 with one identity segment map and null offsets.
        0, 2, 0, 0, 0, 0, 0, 1, 0, 3, 192, 0, 192, 0, 0, 0, 0, 0, 64, 0, 64, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let fvar = (Tag::new(b"fvar"), fvar.as_slice());
    for (name, extra) in [
        (
            "cff2-avar2",
            &[fvar, (Tag::new(b"avar"), avar.as_slice())][..],
        ),
        ("cff2", &[fvar][..]),
    ] {
        assert_instanced_variant(name, "varc-short-cff2.otf", extra, "--gids=*", "TEST=0:1");
    }
}

fn assert_instanced_variant(
    name: &str,
    source: &str,
    extra: &[(Tag, &[u8])],
    selection: &str,
    spec: &str,
) {
    let path = paths::testdata()
        .join("harfbuzz/test/api/fonts")
        .join(source);
    let data = std::fs::read(path).unwrap();
    let font = Font::new(&data, 0).unwrap();
    let mut tables: Vec<_> = font
        .sfnt()
        .records()
        .map(|record| (record.tag, font.table(record.tag).unwrap()))
        .collect();
    tables.extend_from_slice(extra);
    let variant = sofel_write::build_sfnt(&tables).unwrap();
    let dir = std::env::temp_dir().join(format!("sofel-instance-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("source.ttf");
    std::fs::write(&source, variant).unwrap();
    let args = [
        format!("--font-file={}", source.display()),
        selection.to_string(),
        format!("--instance={spec}"),
    ];
    let theirs = harfbuzz(&paths::hb_dump(), &args, &dir.join("reference.ttf"));
    let ours = subset::run_sofel_detailed(&args);
    std::fs::remove_dir_all(dir).unwrap();
    assert!(theirs.is_ok(), "{name}: {theirs:?}");
    if let Some(problem) = compare_instance(&ours, &theirs) {
        panic!("{name}: {problem}");
    }
}

/// sofel ADR 0115 I1, I2 (全数の照合): every font with an `fvar` table
/// under the test data, with each axis specification of
/// [`instance_specs`] and all glyphs, gives HarfBuzz's bytes, or
/// `Unsupported` or `Malformed` where HarfBuzz writes no font. The fonts
/// include the extra fonts (`scripts/fetch-fonts.sh` and the gallery
/// fonts), which CI fetches before the conformance tests. Cases run on
/// the available cores; `SOFEL_SUBSET_HB_REPORT` names a file for the
/// details of every difference, as for [`subsetting_agrees_with_harfbuzz`].
#[test]
fn adr0115_i1_i2_instancing_sweep_agrees_with_harfbuzz() {
    let exe = paths::hb_dump();
    paths::require(&exe, "hb-dump").unwrap_or_else(|e| panic!("{e}"));
    paths::require(&data(), "HarfBuzz test data").unwrap_or_else(|e| panic!("{e}"));
    let testdata = paths::testdata();
    paths::require(
        &testdata.join("extra-fonts/fonts"),
        "extra fonts (scripts/fetch-fonts.sh)",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let cases: Vec<(String, Vec<String>)> = fonts::fvar_fonts(&testdata)
        .into_iter()
        .flat_map(|(path, axes)| {
            let rel = fonts::id(&path, &testdata);
            instance_specs(&axes).into_iter().map(move |spec| {
                (
                    format!("{INSTANCE}{rel}:{spec}"),
                    vec![
                        format!("--font-file={}", path.display()),
                        "--gids=*".to_string(),
                        format!("--instance={spec}"),
                    ],
                )
            })
        })
        .collect();
    assert!(cases.len() > 500, "{} cases", cases.len());
    let dir = std::env::temp_dir().join(format!("sofel-subset-instance-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let mut outcomes: Vec<(usize, Option<String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                let (next, cases, dir, exe) = (&next, &cases, &dir, &exe);
                scope.spawn(move || {
                    let out = dir.join(format!("out{w}"));
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((_, args)) = cases.get(i) else {
                            return done;
                        };
                        let theirs = harfbuzz(exe, args, &out);
                        let ours = subset::run_sofel_detailed(args);
                        done.push((i, compare_instance(&ours, &theirs)));
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    });
    let _ = std::fs::remove_dir_all(&dir);
    outcomes.sort_by_key(|o| o.0);
    let results: Vec<(&str, bool)> = outcomes
        .iter()
        .map(|(i, p)| (cases[*i].0.as_str(), p.is_none()))
        .collect();
    let passed = results.iter().filter(|r| r.1).count();
    eprintln!(
        "instancing sweep vs hb-dump: {passed} of {} agree",
        results.len()
    );
    if let Ok(path) = std::env::var("SOFEL_SUBSET_HB_REPORT") {
        let detail: Vec<String> = outcomes
            .iter()
            .filter_map(|(i, p)| p.as_ref().map(|p| format!("{}: {p}", cases[*i].0)))
            .collect();
        std::fs::write(path, detail.join("\n")).unwrap();
    }
    let problems = expect::judge(
        results.iter().copied(),
        &expected_failures(|id| id.starts_with(INSTANCE)),
    );
    assert!(
        problems.is_empty(),
        "{}",
        expect::report(&problems, "expected-failures-subset-hb.txt")
    );
}

/// sofel ADR 0111 I1: every `+prepared` case gives what the same case
/// without `--preprocess` gives, the output bytes or the error, even
/// where HarfBuzz's own preprocessed output differs.
#[test]
fn adr0111_i1_prepared_cases_match_unprepared_sofel() {
    paths::require(&data(), "HarfBuzz test data").unwrap_or_else(|e| panic!("{e}"));
    let mut checked = 0;
    let mut differ = Vec::new();
    for (id, args) in golem_cases() {
        if !id.ends_with("+prepared") {
            continue;
        }
        let plain: Vec<String> = args
            .iter()
            .filter(|a| a.as_str() != "--preprocess")
            .cloned()
            .collect();
        assert_eq!(plain.len() + 1, args.len(), "{id}");
        if subset::run_sofel(&args) != subset::run_sofel(&plain) {
            differ.push(id);
        }
        checked += 1;
    }
    assert!(checked > 0);
    assert!(
        differ.is_empty(),
        "prepared differs from unprepared: {differ:?}"
    );
}

fn validation_errors(bytes: &[u8]) -> usize {
    let sfnt = Sfnt::new(bytes).unwrap();
    let mut errors = Vec::new();
    validate::sfnt(&sfnt, &mut |diagnostic: Diagnostic| {
        if diagnostic.severity == Severity::Error {
            errors.push(());
        }
    });
    errors.len()
}

#[test]
fn adr0061_i1_upstream_fixture_exceptions_have_valid_outputs() {
    let exe = paths::hb_dump();
    paths::require(&exe, "hb-dump").unwrap();
    paths::require(&data(), "HarfBuzz test data").unwrap();
    let cases: Vec<_> = subset::all_cases(&data())
        .unwrap()
        .into_iter()
        .filter(|case| {
            case.suite == "glyf_partial_instancing_iup"
                && case.instance == "wght=200:300:500,wdth=80:90"
        })
        .collect();
    assert_eq!(cases.len(), 4);
    let dir = std::env::temp_dir().join(format!(
        "sofel-subset-upstream-fixtures-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let output = dir.join("out");
    let mut checked = 0;
    for case in &cases {
        let fixture = std::fs::read(case.expected(&data())).unwrap();
        for prepared in [false, true] {
            let mut args = case.args().unwrap();
            if prepared {
                args.push("--preprocess".into());
            }
            let reference_args: Vec<_> = args
                .iter()
                .map(|arg| {
                    arg.strip_prefix("--instance=")
                        .map_or_else(|| arg.clone(), |range| format!("--variations={range}"))
                })
                .collect();
            let reference = harfbuzz(&exe, &reference_args, &output).unwrap();
            let actual = subset::run_sofel(&args).unwrap();
            assert_eq!(actual, reference, "{} prepared={prepared}", case.id());
            assert_ne!(
                reference,
                fixture,
                "{} prepared={prepared}: saved fixture differs",
                case.id()
            );
            assert_eq!(validation_errors(&actual), 0, "{}: sofel", case.id());
            assert_eq!(validation_errors(&reference), 0, "{}: HarfBuzz", case.id());
            assert_eq!(validation_errors(&fixture), 0, "{}: fixture", case.id());
            checked += 1;
        }
    }
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(checked, 8);
}
