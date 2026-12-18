//! ADR 0114 A1, I1, I4, I5 through the C functions, declared here as C
//! declares them in sofel.h.
//!
//! A1 and I1: the `sofel_math_*` values of the MATH test fonts, at the
//! font's units (NULL scale) and at twice them with ppem 12, at the
//! default location and at each axis's minimum and maximum, equal those
//! of the Rust queries and those of `hb-dump --math`. Skipped without the
//! test data unless `SOFEL_REQUIRE_TESTDATA` is set; without `hb-dump`
//! only the Rust values are compared.
//!
//! I4 and I5: the `sofel_jstf_*` values of the synthetic JSTF fonts
//! equal those of the Rust queries, and are empty without JSTF of
//! version 1.0.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::undocumented_unsafe_blocks,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::arithmetic_side_effects,
    clippy::too_many_arguments
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;
#[path = "../../sofel-font/tests/support/jstf_fixture.rs"]
mod jstf_fixture;
#[path = "../../sofel-font/tests/support/math_lines.rs"]
mod math_lines;

use std::path::{Path, PathBuf};
use std::process::Command;

use math_lines::{Case, MathSource, Part};
use sofel_capi::{
    SofelFont, SofelVariation, sofel_font_create, sofel_font_destroy, sofel_location_create,
    sofel_location_destroy, sofel_scale_create_with_ppem, sofel_scale_destroy,
};
use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::jstf::{JstfModKind, JstfSide};

const OK: i32 = 0;
const INVALID_ARGUMENT: i32 = -12;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KernEntry {
    max_correction_height: i32,
    kern_value: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Variant {
    glyph: u32,
    advance: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GlyphPart {
    glyph: u32,
    start_connector_length: i32,
    end_connector_length: i32,
    full_advance: i32,
    flags: u16,
}

// The handles as C sees them: opaque pointers.
type F = *const core::ffi::c_void;
type L = *const core::ffi::c_void;
type S = *const core::ffi::c_void;

fn f(font: *mut SofelFont) -> F {
    font.cast_const().cast()
}

unsafe extern "C" {
    fn sofel_math_constant(font: F, location: L, scale: S, constant: u32, value: *mut i32) -> i32;
    fn sofel_math_italics_correction(
        font: F,
        location: L,
        scale: S,
        glyph: u32,
        value: *mut i32,
    ) -> i32;
    fn sofel_math_top_accent_attachment(
        font: F,
        location: L,
        scale: S,
        glyph: u32,
        value: *mut i32,
    ) -> i32;
    fn sofel_math_kerning(
        font: F,
        location: L,
        scale: S,
        glyph: u32,
        corner: i32,
        correction_height: i32,
        value: *mut i32,
    ) -> i32;
    fn sofel_math_min_connector_overlap(
        font: F,
        location: L,
        scale: S,
        direction: i32,
        value: *mut i32,
    ) -> i32;
    fn sofel_math_kernings(
        font: F,
        location: L,
        scale: S,
        glyph: u32,
        corner: i32,
        start: usize,
        entries: *mut KernEntry,
        capacity: usize,
        stored: *mut usize,
        total: *mut usize,
    ) -> i32;
    fn sofel_math_variants(
        font: F,
        location: L,
        scale: S,
        glyph: u32,
        direction: i32,
        start: usize,
        variants: *mut Variant,
        capacity: usize,
        stored: *mut usize,
        total: *mut usize,
    ) -> i32;
    fn sofel_math_assembly(
        font: F,
        location: L,
        scale: S,
        glyph: u32,
        direction: i32,
        start: usize,
        parts: *mut GlyphPart,
        capacity: usize,
        stored: *mut usize,
        total: *mut usize,
        italics_correction: *mut i32,
    ) -> i32;

    fn sofel_jstf_has_data(font: F, has_data: *mut i32) -> i32;
    fn sofel_jstf_scripts(
        font: F,
        start: usize,
        tags: *mut u32,
        capacity: usize,
        stored: *mut usize,
        total: *mut usize,
    ) -> i32;
    fn sofel_jstf_extender_glyphs(
        font: F,
        script: u32,
        start: usize,
        glyphs: *mut u32,
        capacity: usize,
        stored: *mut usize,
        total: *mut usize,
    ) -> i32;
    fn sofel_jstf_languages(
        font: F,
        script: u32,
        start: usize,
        tags: *mut u32,
        capacity: usize,
        stored: *mut usize,
        total: *mut usize,
    ) -> i32;
    fn sofel_jstf_priority_count(font: F, script: u32, language: u32, count: *mut usize) -> i32;
    fn sofel_jstf_priority_lookups(
        font: F,
        script: u32,
        language: u32,
        priority: usize,
        side: i32,
        table_tag: u32,
        enable: i32,
        start: usize,
        lookups: *mut u16,
        capacity: usize,
        stored: *mut usize,
        total: *mut usize,
    ) -> i32;
    fn sofel_jstf_max_lookup_count(
        font: F,
        script: u32,
        language: u32,
        priority: usize,
        side: i32,
        count: *mut usize,
    ) -> i32;
}

/// A whole list from a paged C function, read in pages of two to cover
/// `start`.
fn paged<T: Copy + Default>(
    mut call: impl FnMut(usize, *mut T, usize, &mut usize, &mut usize) -> i32,
) -> Vec<T> {
    let (mut stored, mut total) = (usize::MAX, usize::MAX);
    assert_eq!(
        call(0, core::ptr::null_mut(), 0, &mut stored, &mut total),
        OK
    );
    assert_eq!(stored, 0);
    let mut out = Vec::new();
    while out.len() < total {
        let mut page = [T::default(); 2];
        let mut n = 0;
        let mut t = 0;
        assert_eq!(call(out.len(), page.as_mut_ptr(), 2, &mut n, &mut t), OK);
        assert_eq!(t, total);
        assert!(n > 0 && n <= 2);
        out.extend_from_slice(&page[..n]);
    }
    out
}

/// The C functions of one case as a [`MathSource`].
struct CSource {
    font: F,
    location: L,
    scale: S,
}

impl CSource {
    fn scalar(&self, f: impl FnOnce(&mut i32) -> i32) -> i32 {
        let mut value = i32::MIN;
        assert_eq!(f(&mut value), OK);
        value
    }
}

fn dir(vertical: bool) -> i32 {
    // SOFEL_DIRECTION_*: 0 horizontal, 1 vertical.
    i32::from(vertical)
}

impl MathSource for CSource {
    fn constant(&self, constant: u32) -> i32 {
        self.scalar(|v| unsafe {
            sofel_math_constant(self.font, self.location, self.scale, constant, v)
        })
    }
    fn overlap(&self, vertical: bool) -> i32 {
        self.scalar(|v| unsafe {
            sofel_math_min_connector_overlap(self.font, self.location, self.scale, dir(vertical), v)
        })
    }
    fn italics_correction(&self, glyph: u32) -> i32 {
        self.scalar(|v| unsafe {
            sofel_math_italics_correction(self.font, self.location, self.scale, glyph, v)
        })
    }
    fn top_accent(&self, glyph: u32) -> i32 {
        self.scalar(|v| unsafe {
            sofel_math_top_accent_attachment(self.font, self.location, self.scale, glyph, v)
        })
    }
    fn kernings(&self, glyph: u32, corner: u32) -> Vec<(i32, i32)> {
        paged(|start, out, cap, stored, total| unsafe {
            sofel_math_kernings(
                self.font,
                self.location,
                self.scale,
                glyph,
                corner as i32,
                start,
                out,
                cap,
                stored,
                total,
            )
        })
        .iter()
        .map(|e: &KernEntry| (e.max_correction_height, e.kern_value))
        .collect()
    }
    fn kerning(&self, glyph: u32, corner: u32, height: i32) -> i32 {
        self.scalar(|v| unsafe {
            sofel_math_kerning(
                self.font,
                self.location,
                self.scale,
                glyph,
                corner as i32,
                height,
                v,
            )
        })
    }
    fn variants(&self, glyph: u32, vertical: bool) -> Vec<(u32, i32)> {
        paged(|start, out, cap, stored, total| unsafe {
            sofel_math_variants(
                self.font,
                self.location,
                self.scale,
                glyph,
                dir(vertical),
                start,
                out,
                cap,
                stored,
                total,
            )
        })
        .iter()
        .map(|v: &Variant| (v.glyph, v.advance))
        .collect()
    }
    fn assembly(&self, glyph: u32, vertical: bool) -> (i32, Vec<Part>) {
        let mut italics = i32::MIN;
        let parts = paged(|start, out, cap, stored, total| unsafe {
            sofel_math_assembly(
                self.font,
                self.location,
                self.scale,
                glyph,
                dir(vertical),
                start,
                out,
                cap,
                stored,
                total,
                &mut italics,
            )
        });
        (
            italics,
            parts
                .iter()
                .map(|p: &GlyphPart| {
                    (
                        p.glyph,
                        p.start_connector_length,
                        p.end_connector_length,
                        p.full_advance,
                        p.flags,
                    )
                })
                .collect(),
        )
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The lines of each case of `hb-dump --math` for face 0, by the words
/// after `case`.
fn hb_cases(exe: &Path, font: &Path) -> Vec<(String, Vec<String>)> {
    let out = Command::new(exe).arg("--math").arg(font).output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let mut cases: Vec<(String, Vec<String>)> = Vec::new();
    let mut in_case = false;
    for line in text.split("end\n").next().unwrap().lines() {
        if let Some(words) = line.strip_prefix("case ") {
            cases.push((words.to_string(), Vec::new()));
            in_case = true;
        } else if line == "endcase" {
            in_case = false;
        } else if in_case {
            cases.last_mut().unwrap().1.push(line.to_string());
        }
    }
    cases
}

/// The C lines of `case` for the font of `bytes`.
fn c_lines(bytes: &[u8], case: &Case, glyphs: u32) -> Vec<String> {
    let mut error = -99;
    let font = unsafe { sofel_font_create(bytes.as_ptr(), bytes.len(), 0, &mut error) };
    assert_eq!(error, OK);
    let variations: Vec<SofelVariation> = case
        .variation
        .iter()
        .map(|&(tag, value)| SofelVariation {
            tag: tag.to_u32(),
            value,
        })
        .collect();
    let mut location = core::ptr::null_mut();
    assert_eq!(
        unsafe {
            sofel_location_create(
                font,
                u32::MAX,
                variations.as_ptr(),
                variations.len(),
                &mut location,
            )
        },
        OK
    );
    // The font's units: a NULL scale (ADR 0114).
    let scale = if case.ppem == 0 {
        core::ptr::null_mut()
    } else {
        let s = unsafe {
            sofel_scale_create_with_ppem(
                font, case.scale, case.scale, case.ppem, case.ppem, &mut error,
            )
        };
        assert_eq!(error, OK);
        s
    };
    let lines = math_lines::lines(
        &CSource {
            font: f(font),
            location: location.cast_const().cast::<core::ffi::c_void>(),
            scale: scale.cast_const().cast::<core::ffi::c_void>(),
        },
        glyphs,
    );
    unsafe {
        sofel_scale_destroy(scale);
        sofel_location_destroy(location);
        sofel_font_destroy(font);
    }
    lines
}

#[test]
fn adr0114_a1_i1_c_math_functions_agree_with_harfbuzz() {
    let testdata = std::env::var_os("SOFEL_TESTDATA")
        .map_or_else(|| root().join("target/testdata"), PathBuf::from);
    let hb_dump = std::env::var_os("SOFEL_HB_DUMP")
        .map_or_else(|| root().join("target/hb-dump/hb-dump"), PathBuf::from);
    let fonts = [
        "harfbuzz/test/api/fonts/MathTestFontFull.otf",
        "harfbuzz/test/api/fonts/MathTestFontEmpty.otf",
        "harfbuzz/test/api/fonts/MathTestFontPartial3.otf",
        "harfbuzz/test/api/fonts/MathTestFontPretendToBeCambria.ttf",
        "harfbuzz/test/api/fonts/math-variations.ttf",
        "harfbuzz/test/subset/data/fonts/STIXTwoMath-Regular.ttf",
    ];
    if !testdata.join(fonts[0]).exists() {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "no test data; run scripts/fetch-testdata.sh"
        );
        eprintln!("no test data; skipped");
        return;
    }
    let with_hb = hb_dump.exists();
    if !with_hb {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_HB_DUMP").is_none(),
            "missing {}; run tools/hb-dump/build.sh",
            hb_dump.display()
        );
        eprintln!("no hb-dump; comparing with the Rust queries only");
    }
    let mut compared = 0;
    for name in fonts {
        let path = testdata.join(name);
        let bytes = std::fs::read(&path).unwrap();
        let font = Font::new(&bytes, 0).unwrap();
        let glyphs = font.num_glyphs();
        let hb = with_hb.then(|| hb_cases(&hb_dump, &path));
        for (i, case) in Case::all(&font).iter().enumerate() {
            let ours = c_lines(&bytes, case, glyphs);
            assert_eq!(
                ours,
                math_lines::rust_lines(&font, case, glyphs),
                "{name} {case:?}: C and Rust"
            );
            if let Some(hb) = &hb {
                assert_eq!(Case::parse(&hb[i].0).as_ref(), Some(case), "{name}");
                assert_eq!(ours, hb[i].1, "{name} {case:?}: C and HarfBuzz");
            }
            compared += 1;
        }
    }
    // Two cases for each font, eight more for the two axes of
    // math-variations.ttf.
    assert_eq!(compared, 2 * fonts.len() + 8);
}

/// The C values of a JSTF font in the lines of `hb-dump --jstf`.
fn c_jstf_lines(bytes: &[u8]) -> (bool, Vec<String>) {
    let mut error = -99;
    let font = unsafe { sofel_font_create(bytes.as_ptr(), bytes.len(), 0, &mut error) };
    assert_eq!(error, OK);
    let mut has_data = -1;
    assert_eq!(unsafe { sofel_jstf_has_data(f(font), &mut has_data) }, OK);
    let text = |t: u32| -> String { t.to_be_bytes().iter().map(|&b| char::from(b)).collect() };
    let scripts: Vec<u32> =
        paged(|s, o, c, st, t| unsafe { sofel_jstf_scripts(f(font), s, o, c, st, t) });
    let mut lines = Vec::new();
    for &script in &scripts {
        lines.push(format!("script {}", text(script)));
        let glyphs: Vec<u32> = paged(|s, o, c, st, t| unsafe {
            sofel_jstf_extender_glyphs(f(font), script, s, o, c, st, t)
        });
        let glyphs: String = glyphs.iter().map(|g| format!(" {g}")).collect();
        lines.push(format!("extender {}{glyphs}", text(script)));
        let languages: Vec<u32> = paged(|s, o, c, st, t| unsafe {
            sofel_jstf_languages(f(font), script, s, o, c, st, t)
        });
        for language in std::iter::once(0).chain(languages) {
            let l = if language == 0 {
                "-".to_string()
            } else {
                text(language)
            };
            let mut count = usize::MAX;
            assert_eq!(
                unsafe { sofel_jstf_priority_count(f(font), script, language, &mut count) },
                OK
            );
            lines.push(format!("language {} {l} {count}", text(script)));
            for p in 0..count {
                let mut line = format!("priority {} {l} {p}", text(script));
                for side in [0, 1] {
                    for (table, enable) in [(b"GSUB", 1), (b"GSUB", 0), (b"GPOS", 1), (b"GPOS", 0)]
                    {
                        let tag = u32::from_be_bytes(*table);
                        let list: Vec<u16> = paged(|s, o, c, st, t| unsafe {
                            sofel_jstf_priority_lookups(
                                f(font),
                                script,
                                language,
                                p,
                                side,
                                tag,
                                enable,
                                s,
                                o,
                                c,
                                st,
                                t,
                            )
                        });
                        line.push(' ');
                        if list.is_empty() {
                            line.push('-');
                        } else {
                            let items: Vec<String> = list.iter().map(u16::to_string).collect();
                            line.push_str(&items.join(","));
                        }
                    }
                    let mut max = usize::MAX;
                    assert_eq!(
                        unsafe {
                            sofel_jstf_max_lookup_count(
                                f(font),
                                script,
                                language,
                                p,
                                side,
                                &mut max,
                            )
                        },
                        OK
                    );
                    line.push_str(&format!(" {max}"));
                }
                lines.push(line);
            }
        }
    }
    unsafe { sofel_font_destroy(font) };
    (has_data == 1, lines)
}

/// The Rust values in the same lines.
fn rust_jstf_lines(bytes: &[u8]) -> (bool, Vec<String>) {
    let font = Font::new(bytes, 0).unwrap();
    let Some(jstf) = font.jstf() else {
        return (false, Vec::new());
    };
    let text = |t: Tag| -> String { t.0.iter().map(|&b| char::from(b)).collect() };
    let mut lines = Vec::new();
    for script in jstf.scripts() {
        lines.push(format!("script {}", text(script)));
        let glyphs: String = jstf
            .extender_glyphs(script)
            .iter()
            .map(|g| format!(" {}", g.0))
            .collect();
        lines.push(format!("extender {}{glyphs}", text(script)));
        for language in std::iter::once(None).chain(jstf.languages(script).map(Some)) {
            let l = language.map_or_else(|| "-".to_string(), text);
            let count = jstf.priority_count(script, language);
            lines.push(format!("language {} {l} {count}", text(script)));
            for p in 0..count {
                let priority = jstf.priority(script, language, p).unwrap();
                let mut line = format!("priority {} {l} {p}", text(script));
                for side in [JstfSide::Shrinkage, JstfSide::Extension] {
                    for kind in JstfModKind::ALL {
                        let list = priority.lookups(side, kind);
                        line.push(' ');
                        if list.is_empty() {
                            line.push('-');
                        } else {
                            let items: Vec<String> = list.iter().map(u16::to_string).collect();
                            line.push_str(&items.join(","));
                        }
                    }
                    line.push_str(&format!(" {}", priority.max_lookup_count(side)));
                }
                lines.push(line);
            }
        }
    }
    (true, lines)
}

#[test]
fn adr0114_i4_i5_c_jstf_functions_agree_with_rust() {
    for (name, table) in jstf_fixture::cases() {
        let bytes = jstf_fixture::font(table);
        let (c_has, c) = c_jstf_lines(&bytes);
        let (rust_has, rust) = rust_jstf_lines(&bytes);
        assert_eq!(c_has, rust_has, "{name}");
        assert_eq!(c, rust, "{name}");
        let expect_data = !matches!(name, "none" | "version-1.1");
        assert_eq!(c_has, expect_data, "{name}");
        assert_eq!(c.is_empty(), !expect_data, "{name}");
    }
}

#[test]
fn adr0114_i5_c_jstf_functions_without_data_and_bad_arguments() {
    let bytes = jstf_fixture::font(Some(jstf_fixture::sample()));
    let mut error = -99;
    let font = unsafe { sofel_font_create(bytes.as_ptr(), bytes.len(), 0, &mut error) };
    let arab = u32::from_be_bytes(*b"arab");
    let gsub = u32::from_be_bytes(*b"GSUB");
    let (mut stored, mut total) = (9, 9);
    let mut lookups = [0u16; 4];
    // A priority not below the count, an unknown script and language.
    for (script, language, priority) in [
        (arab, 0, 3),
        (u32::from_be_bytes(*b"cyrl"), 0, 0),
        (arab, u32::from_be_bytes(*b"ENG "), 0),
    ] {
        assert_eq!(
            unsafe {
                sofel_jstf_priority_lookups(
                    f(font),
                    script,
                    language,
                    priority,
                    0,
                    gsub,
                    1,
                    0,
                    lookups.as_mut_ptr(),
                    4,
                    &mut stored,
                    &mut total,
                )
            },
            OK
        );
        assert_eq!((stored, total), (0, 0));
        let mut count = 9;
        assert_eq!(
            unsafe {
                sofel_jstf_max_lookup_count(f(font), script, language, priority, 1, &mut count)
            },
            OK
        );
        assert_eq!(count, 0);
    }
    // Bad side, table and enable values.
    for (side, table, enable) in [
        (2, gsub, 1),
        (0, u32::from_be_bytes(*b"GDEF"), 1),
        (0, gsub, 2),
    ] {
        assert_eq!(
            unsafe {
                sofel_jstf_priority_lookups(
                    f(font),
                    arab,
                    0,
                    0,
                    side,
                    table,
                    enable,
                    0,
                    lookups.as_mut_ptr(),
                    4,
                    &mut stored,
                    &mut total,
                )
            },
            INVALID_ARGUMENT
        );
    }
    let mut count = 0;
    assert_eq!(
        unsafe { sofel_jstf_max_lookup_count(f(font), arab, 0, 0, -1, &mut count) },
        INVALID_ARGUMENT
    );
    assert_eq!(
        unsafe { sofel_jstf_priority_count(core::ptr::null(), arab, 0, &mut count) },
        -1
    );
    unsafe { sofel_font_destroy(font) };
}
