//! The test fonts: the sfnt fonts and collections among HarfBuzz's test
//! fonts (ADR 0008).

use std::path::{Path, PathBuf};

const SFNT_MAGIC: [[u8; 4]; 5] = [*b"\x00\x01\x00\x00", *b"OTTO", *b"true", *b"typ1", *b"ttcf"];

/// The sfnt fonts and collections under the fetched HarfBuzz tests, sorted.
pub fn harfbuzz_fonts(testdata: &Path) -> Vec<PathBuf> {
    let hb = testdata.join("harfbuzz/test");
    let mut dirs = vec![hb.join("subset/data/fonts")];
    if let Ok(entries) = std::fs::read_dir(hb.join("shape/data")) {
        dirs.extend(entries.flatten().map(|e| e.path().join("fonts")));
    }
    let mut out: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|entries| entries.flatten().map(|e| e.path()))
        .filter(|p| {
            std::fs::read(p)
                .ok()
                .and_then(|b| b.first_chunk::<4>().copied())
                .is_some_and(|h| SFNT_MAGIC.contains(&h))
        })
        .collect();
    out.sort();
    out
}

/// The fonts of the FreeType comparison (ADR 0008,
/// `conformance/expected-failures-freetype.txt`): [`harfbuzz_fonts`] and
/// the Mac resource-fork files (dfont) among HarfBuzz's test fonts,
/// sorted.
pub fn freetype_fonts(testdata: &Path) -> Vec<PathBuf> {
    let hb = testdata.join("harfbuzz/test");
    let mut dirs = vec![hb.join("subset/data/fonts")];
    if let Ok(entries) = std::fs::read_dir(hb.join("shape/data")) {
        dirs.extend(entries.flatten().map(|e| e.path().join("fonts")));
    }
    let mut out: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|entries| entries.flatten().map(|e| e.path()))
        .filter(|p| {
            std::fs::read(p)
                .ok()
                .and_then(|b| b.first_chunk::<4>().copied())
                .is_some_and(|h| SFNT_MAGIC.contains(&h) || h == *b"\x00\x00\x01\x00")
        })
        .collect();
    out.sort();
    out
}

/// The path of `font` relative to the test data, for item identifiers.
pub fn id(font: &Path, testdata: &Path) -> String {
    font.strip_prefix(testdata)
        .unwrap_or(font)
        .display()
        .to_string()
}

/// HarfBuzz's API test fonts with BASE tables (`test/api/fonts/base*.ttf`),
/// sorted. The shaping and subsetting fonts have few BASE tables, so the
/// baseline comparison adds these (ADR 0017).
pub fn harfbuzz_base_fonts(testdata: &Path) -> Vec<PathBuf> {
    let dir = testdata.join("harfbuzz/test/api/fonts");
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("base") && n.ends_with(".ttf"))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// The test fonts that may have a MATH table (ADR 0091): the fonts of
/// [`harfbuzz_fonts`], the sfnt fonts of HarfBuzz's API tests
/// (`test/api/fonts/`, where `MathTestFont*` and `math-variations.ttf`
/// are) and of the extra fonts (`extra-fonts/fonts/`, when fetched) whose
/// bytes contain the tag `MATH`, and HarfBuzz's nine MATH test fonts
/// (with `MathTestFontNone.otf`, which has none), sorted.
pub fn math_candidate_fonts(testdata: &Path) -> Vec<PathBuf> {
    let sfnt_files = |dir: PathBuf| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|entries| entries.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    };
    let mut out: Vec<PathBuf> = harfbuzz_fonts(testdata)
        .into_iter()
        .chain(sfnt_files(testdata.join("harfbuzz/test/api/fonts")))
        .chain(sfnt_files(testdata.join("extra-fonts/fonts")))
        .filter(|p| {
            let named = p
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("MathTestFont") || n == "math-variations.ttf");
            std::fs::read(p).is_ok_and(|b| {
                b.first_chunk::<4>().is_some_and(|h| SFNT_MAGIC.contains(h))
                    && (named || b.windows(4).any(|w| w == b"MATH"))
            })
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// One axis of an `fvar` table: its tag and its minimum, default and
/// maximum values.
#[derive(Clone, Debug, PartialEq)]
pub struct FvarAxis {
    pub tag: String,
    pub min: f64,
    pub default: f64,
    pub max: f64,
}

/// The axes of the `fvar` table of a single sfnt font (not a collection),
/// read from the bytes without sofel, or `None` when the file is not
/// such a font or has no readable `fvar` table.
pub fn fvar_axes(bytes: &[u8]) -> Option<Vec<FvarAxis>> {
    let u16_at = |b: &[u8], o: usize| b.get(o..o + 2).map(|s| u16::from_be_bytes([s[0], s[1]]));
    let u32_at = |b: &[u8], o: usize| {
        b.get(o..o + 4)
            .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    };
    let head = bytes.first_chunk::<4>()?;
    if head == b"ttcf" || !SFNT_MAGIC.contains(head) {
        return None;
    }
    let tables = usize::from(u16_at(bytes, 4)?);
    let (offset, length) = (0..tables).find_map(|i| {
        let r = 12 + 16 * i;
        (bytes.get(r..r + 4)? == b"fvar")
            .then(|| Some((u32_at(bytes, r + 8)?, u32_at(bytes, r + 12)?)))?
    })?;
    let fvar = bytes.get(offset as usize..(offset as usize).checked_add(length as usize)?)?;
    let array = usize::from(u16_at(fvar, 4)?);
    let count = usize::from(u16_at(fvar, 8)?);
    let size = usize::from(u16_at(fvar, 10)?);
    let fixed = |o: usize| u32_at(fvar, o).map(|v| f64::from(v as i32) / 65536.0);
    (0..count)
        .map(|i| {
            let a = array + i * size;
            Some(FvarAxis {
                tag: String::from_utf8_lossy(fvar.get(a..a + 4)?).into_owned(),
                min: fixed(a + 4)?,
                default: fixed(a + 8)?,
                max: fixed(a + 12)?,
            })
        })
        .collect()
}

/// The single sfnt fonts with an `fvar` table under the test data (ADR
/// 0115, 全数の照合): the files named `*.ttf` or `*.otf` under `testdata`
/// except HarfBuzz's expected subsetting outputs
/// (`harfbuzz/test/subset/data/expected/`), with their axes, sorted by
/// path. The fuzzers' inputs without such a name are left out.
pub fn fvar_fonts(testdata: &Path) -> Vec<(PathBuf, Vec<FvarAxis>)> {
    fn walk(dir: &Path, skip: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path == skip {
                continue;
            }
            if path.is_dir() {
                walk(&path, skip, out);
            } else if path.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
            {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(
        testdata,
        &testdata.join("harfbuzz/test/subset/data/expected"),
        &mut files,
    );
    files.sort();
    files
        .into_iter()
        .filter_map(|p| {
            let axes = fvar_axes(&std::fs::read(&p).ok()?)?;
            (!axes.is_empty()).then_some((p, axes))
        })
        .collect()
}
