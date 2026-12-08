//! Looking up characters in a charmap given by its number (sofel ADR
//! 0104): `sofel_font::Font::ft_charmap_glyph` and
//! `sofel_font::Font::ft_charmap_next` against the `cmap` and `map` lines
//! of `ft-dump` and the `index` lines of `ft-dump --char-index`, on the
//! fonts of the FreeType comparison (I1, I2, I5) and on fonts built for
//! the cases of the ADR's table. The declarations and the code of
//! FreeType 2.15.0 and HarfBuzz 15.1.0 the ADR relies on are checked in
//! the trees of those tags. I3 and I4, and I5 through the C ABI, are in
//! sofel-capi's `tests/adr0104.rs`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use build::*;
use sofel_conformance::dump::parse_ft_dump;
use sofel_conformance::{fonts, paths};
use sofel_font::read::GlyphId;
use sofel_font::{Font, InvalidCharmap};

fn ft_dump() -> PathBuf {
    let exe = paths::ft_dump();
    paths::require(&exe, "ft-dump").unwrap();
    exe
}

/// One charmap as FreeType gives it: the `cmap` line, the `map` lines
/// and the `index` lines.
#[derive(Debug, Default, Clone)]
struct FtCharmap {
    platform: u16,
    encoding: u16,
    format: i64,
    maps: Vec<(u32, u32)>,
    index: Vec<(u32, u32)>,
}

/// The charmaps of each face FreeType opens.
fn ft_charmaps(exe: &Path, path: &Path) -> Option<BTreeMap<u32, Vec<FtCharmap>>> {
    let out = Command::new(exe).arg(path).output().unwrap();
    if !out.status.success() {
        return None;
    }
    let faces = parse_ft_dump(&String::from_utf8(out.stdout).unwrap()).unwrap();
    let mut result: BTreeMap<u32, Vec<FtCharmap>> = faces
        .into_iter()
        .filter(|f| f.error.is_none())
        .map(|f| {
            let maps = f
                .charmaps
                .iter()
                .map(|c| FtCharmap {
                    platform: c.platform,
                    encoding: c.encoding,
                    format: c.format,
                    maps: c.maps.clone(),
                    index: Vec::new(),
                })
                .collect();
            (f.index, maps)
        })
        .collect();
    let out = Command::new(exe)
        .arg("--char-index")
        .arg(path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ft-dump --char-index {}",
        path.display()
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let mut face = None;
    let mut charmap = 0usize;
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "face" => {
                face = Some(words[1].parse::<u32>().unwrap());
                charmap = 0;
            }
            "cmap" => charmap += 1,
            "index" => {
                let maps = result.get_mut(&face.unwrap()).unwrap();
                let pair = (words[1].parse().unwrap(), words[2].parse().unwrap());
                maps[charmap - 1].index.push(pair);
            }
            _ => {}
        }
    }
    Some(result)
}

/// What the comparison covered.
#[derive(Default, Debug, Clone, Copy)]
struct Coverage {
    charmaps: usize,
    refused: usize,
    names: usize,
    adobe: usize,
    mapped: usize,
    unmapped: usize,
}

impl Coverage {
    fn add(&mut self, o: Coverage) {
        self.charmaps += o.charmaps;
        self.refused += o.refused;
        self.names += o.names;
        self.adobe += o.adobe;
        self.mapped += o.mapped;
        self.unmapped += o.unmapped;
    }
}

/// sofel's walk of a charmap: (0, glyph) when code 0 maps, then
/// `ft_charmap_next` from 0 up to `None`.
fn sofel_walk(font: &Font<'_>, charmap: usize) -> Result<Vec<(u32, u32)>, String> {
    let mut out = Vec::new();
    if let Some(g) = font
        .ft_charmap_glyph(charmap, 0)
        .map_err(|e| format!("{e:?}"))?
    {
        out.push((0, g.0));
    }
    let mut code = 0u32;
    while let Some((next, g)) = font
        .ft_charmap_next(charmap, code)
        .map_err(|e| format!("{e:?}"))?
    {
        if next <= code {
            return Err(format!("next of {code} is {next}"));
        }
        out.push((next, g.0));
        code = next;
    }
    Ok(out)
}

/// Checks the face against FreeType's charmaps `maps`: their number, and
/// that the number of charmaps is refused (I5). `false` when the
/// charmaps cannot be compared.
fn check_face(font: &Font<'_>, maps: &[FtCharmap], at: &str, problems: &mut Vec<String>) -> bool {
    let count = font.ft_charmaps().len();
    if count != maps.len() {
        problems.push(format!("{at}: {} charmaps, sofel {count}", maps.len()));
        return false;
    }
    for r in [
        font.ft_charmap_glyph(count, 0x41).map(|_| ()),
        font.ft_charmap_next(count, 0).map(|_| ()),
    ] {
        if r != Err(InvalidCharmap) {
            problems.push(format!("{at}: charmap {count} gives {r:?}"));
        }
    }
    true
}

/// Compares charmap `m` with FreeType's `ft` (I1, I2, I5).
fn compare_charmap(font: &Font<'_>, m: usize, ft: &FtCharmap, at: &str) -> (Vec<String>, Coverage) {
    let mut cov = Coverage::default();
    let mut problems = Vec::new();
    let at = format!("{at}:{m}:{}:{}:{}", ft.platform, ft.encoding, ft.format);
    cov.charmaps += 1;
    if ft.format == 14 || ft.format == 15 {
        // I5: FreeType does not select these.
        cov.refused += 1;
        let g = font.ft_charmap_glyph(m, 0x41);
        let n = font.ft_charmap_next(m, 0);
        if g != Err(InvalidCharmap) || n != Err(InvalidCharmap) {
            problems.push(format!("{at}: glyph {g:?}, next {n:?}"));
        }
        return (problems, cov);
    }
    cov.names += usize::from(ft.format == -1 && ft.platform == 3);
    cov.adobe += usize::from(ft.platform == 7);
    // I2: the walk.
    match sofel_walk(font, m) {
        Ok(walk) if walk == ft.maps => {}
        Ok(walk) => {
            let first = walk
                .iter()
                .zip(&ft.maps)
                .position(|(a, b)| a != b)
                .unwrap_or(walk.len().min(ft.maps.len()));
            problems.push(format!(
                "{at}: walk differs at {first} (FreeType {} pairs {:?}, sofel {} pairs {:?})",
                ft.maps.len(),
                ft.maps.get(first),
                walk.len(),
                walk.get(first)
            ));
        }
        Err(e) => problems.push(format!("{at}: {e}")),
    }
    // I1: FT_Get_Char_Index of the mapped codes and of the sample.
    for &(code, glyph) in ft.maps.iter().chain(&ft.index) {
        let ours = font.ft_charmap_glyph(m, code);
        let want = Ok((glyph != 0).then_some(GlyphId(glyph)));
        if ours != want {
            problems.push(format!(
                "{at}: code {code}: FreeType {glyph}, sofel {ours:?}"
            ));
        }
    }
    cov.mapped += ft.maps.len();
    cov.unmapped += ft.index.len();
    (problems, cov)
}

/// Compares every charmap of every face of `path` with FreeType.
fn compare(exe: &Path, path: &Path, id: &str) -> (Vec<String>, Coverage) {
    let mut cov = Coverage::default();
    let mut problems = Vec::new();
    let Some(ft) = ft_charmaps(exe, path) else {
        return (problems, cov);
    };
    let bytes = std::fs::read(path).unwrap();
    for (index, maps) in ft {
        let at = format!("{id}#{index}");
        let Ok(font) = Font::new(&bytes, index) else {
            problems.push(format!("{at}: sofel cannot open the face"));
            continue;
        };
        if !check_face(&font, &maps, &at, &mut problems) {
            continue;
        }
        for (m, ft) in maps.iter().enumerate() {
            let (p, c) = compare_charmap(&font, m, ft, &at);
            problems.extend(p);
            cov.add(c);
        }
    }
    (problems, cov)
}

fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::sync::Mutex<Option<R>>> =
        items.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..n {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    *results[i].lock().unwrap() = Some(f(item));
                }
            });
        }
    });
    results
        .into_iter()
        .map(|r| r.into_inner().unwrap().unwrap())
        .collect()
}

fn report(problems: &[String]) -> String {
    format!(
        "{} differences:\n{}",
        problems.len(),
        problems
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    )
}

#[test]
fn adr0104_i1_i2_i5_charmap_lookups_match_freetype() {
    let exe = ft_dump();
    let testdata = paths::testdata();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data").unwrap();
    let fonts = fonts::freetype_fonts(&testdata);
    assert!(fonts.len() > 600, "found only {} fonts", fonts.len());
    // FreeType's charmaps of each face, then each charmap on its own, as
    // a lookup validates the subtables at every call.
    let faces = parallel(&fonts, |path| {
        let id = fonts::id(path, &testdata);
        let bytes = std::fs::read(path).unwrap();
        let mut problems = Vec::new();
        let mut kept = Vec::new();
        for (index, maps) in ft_charmaps(&exe, path).unwrap_or_default() {
            let at = format!("{id}#{index}");
            match Font::new(&bytes, index) {
                Ok(font) if check_face(&font, &maps, &at, &mut problems) => {
                    kept.push((index, at, maps));
                }
                Ok(_) => {}
                Err(_) => problems.push(format!("{at}: sofel cannot open the face")),
            }
        }
        (bytes, kept, problems)
    });
    let units: Vec<(usize, usize, usize)> = faces
        .iter()
        .enumerate()
        .flat_map(|(f, (_, kept, _))| {
            kept.iter()
                .enumerate()
                .flat_map(move |(k, (_, _, maps))| (0..maps.len()).map(move |m| (f, k, m)))
        })
        .collect();
    // The longest first, so that they do not end the run alone.
    let mut units = units;
    units.sort_by_key(|&(f, k, m)| std::cmp::Reverse(faces[f].1[k].2[m].maps.len()));
    let results = parallel(&units, |&(f, k, m)| {
        let (bytes, kept, _) = &faces[f];
        let (index, at, maps) = &kept[k];
        let font = Font::new(bytes, *index).unwrap();
        compare_charmap(&font, m, &maps[m], at)
    });
    let mut cov = Coverage::default();
    let mut problems: Vec<String> = faces.iter().flat_map(|(_, _, p)| p.clone()).collect();
    for (p, c) in results {
        problems.extend(p);
        cov.add(c);
    }
    eprintln!(
        "{} fonts, {cov:?}, {} differences",
        fonts.len(),
        problems.len()
    );
    assert!(cov.adobe > 0, "no charmap of the CFF Encoding was compared");
    assert!(cov.refused > 0, "no charmap of format 14 was compared");
    assert!(cov.unmapped > 0 && cov.mapped > 0, "{cov:?}");
    assert!(problems.is_empty(), "{}", report(&problems));
}

fn write_temp(name: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("sofel-adr0104-{}-{name}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A glyf font of `glyphs` glyphs whose `cmap` is `cmap_table` (none for
/// `None`), with `extra` tables.
fn built(
    glyphs: usize,
    cmap_table: Option<Vec<u8>>,
    extra: Vec<(&'static [u8; 4], Vec<u8>)>,
) -> Vec<u8> {
    let outline = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(0, 700), Pt::On(500, 0)]],
        false,
        &[],
    );
    let list: Vec<Vec<u8>> = (0..glyphs)
        .map(|g| if g == 0 { Vec::new() } else { outline.clone() })
        .collect();
    let bytes = glyph_font_with(&list, false, false, Vec::new());
    let font = sofel_font::read::sfnt::Sfnt::new(&bytes).unwrap();
    let mut tables: Vec<(&'static [u8; 4], Vec<u8>)> = Vec::new();
    for tag in [b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp"] {
        tables.push((
            tag,
            font.table(sofel_font::read::Tag::new(tag))
                .unwrap()
                .to_vec(),
        ));
    }
    if let Some(c) = cmap_table {
        tables.push((b"cmap", c));
    }
    tables.extend(extra);
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

/// The fonts of the ADR's table, with what each must cover.
fn cases() -> Vec<(&'static str, Vec<u8>)> {
    let uvs = cmap14_15(
        false,
        &[Uvs {
            selector: 0xFE00,
            defaults: Some(vec![(0x41, 0)]),
            mappings: Some(vec![(0x42, 1)]),
        }],
    );
    vec![
        (
            // 0x42 and 0x43 map to glyphs not below numGlyphs (2).
            "glyphs-past-the-end.ttf",
            built(
                2,
                Some(cmap(&[(
                    3,
                    1,
                    cmap4(&[
                        seg(0x41, 0x43, 1 - 0x41),
                        seg(0x45, 0x45, 1 - 0x45),
                        seg(0xFFFF, 0xFFFF, 1),
                    ]),
                )])),
                Vec::new(),
            ),
        ),
        (
            // FreeType makes a (3, 1) charmap from the glyph names.
            "names.ttf",
            built(3, None, vec![(b"post", post2(&[0, 36, 37], &[]))]),
        ),
        (
            // A charmap with no character, and one of format 14.
            "empty-and-uvs.ttf",
            built(
                2,
                Some(cmap(&[
                    (0, 5, uvs),
                    (3, 1, cmap4(&[seg(0xFFFF, 0xFFFF, 1)])),
                    (3, 10, cmap12_13(12, &[(0xFFFF_FFF0, 0xFFFF_FFFF, 1)])),
                ])),
                Vec::new(),
            ),
        ),
    ]
}

#[test]
fn adr0104_i1_i2_i5_built_fonts_match_freetype() {
    let exe = ft_dump();
    for (name, bytes) in cases() {
        let path = write_temp(name, &bytes);
        let (problems, cov) = compare(&exe, &path, name);
        std::fs::remove_file(&path).unwrap();
        assert!(cov.charmaps > 0, "{name}: FreeType reads no charmap");
        assert!(problems.is_empty(), "{name}: {}", report(&problems));
        let font = Font::new(&bytes, 0).unwrap();
        match name {
            "glyphs-past-the-end.ttf" => {
                assert_eq!(font.ft_charmap_glyph(0, 0x41), Ok(Some(GlyphId(1))));
                assert_eq!(font.ft_charmap_glyph(0, 0x42), Ok(None));
                assert_eq!(font.ft_charmap_next(0, 0x41), Ok(Some((0x45, GlyphId(1)))));
            }
            "names.ttf" => {
                assert_eq!(cov.names, 1, "{name}");
                assert_eq!(font.ft_charmap_glyph(0, 0x41), Ok(Some(GlyphId(1))));
                assert_eq!(font.ft_charmap_next(0, 0x41), Ok(Some((0x42, GlyphId(2)))));
            }
            _ => {
                assert_eq!(cov.refused, 1, "{name}");
                assert_eq!(font.ft_charmap_glyph(0, 0x41), Err(InvalidCharmap));
                assert_eq!(font.ft_charmap_next(1, 0), Ok(None));
                assert_eq!(font.ft_charmap_next(2, 0xFFFF_FFF0), Ok(None));
                assert_eq!(font.ft_charmap_next(2, 0xFFFF_FFFF), Ok(None));
                assert_eq!(font.ft_charmap_glyph(3, 0), Err(InvalidCharmap));
            }
        }
    }
}

/// Root ADR 0175 I5: `ft_charmap_next` walks the same codes as
/// `FT_Get_Next_Char` on the cmaps of formats 8, 12 and 13 whose groups
/// FreeType skips, and on the fonts of the ADR's table and of the
/// comparison of the automatic hinter.
#[test]
fn adr0175_i5_charmap_next_matches_freetype() {
    let exe = ft_dump();
    let mut is32 = [0u8; 8192];
    is32[0x1000 >> 3] |= 0x80 >> (0x1000 & 7);
    let built_cases: Vec<(&str, Vec<u8>)> = vec![
        (
            // The glyph overflows in the middle of a group that passes
            // the validation.
            "f12-overflow.ttf",
            built(
                5,
                Some(cmap(&[(
                    3,
                    10,
                    cmap12_13(12, &[(0x20, 0x21, 3), (0x50, 0xFFFF_FFFF, 0xFFFF_FFF0)]),
                )])),
                Vec::new(),
            ),
        ),
        (
            // The glyph reaches the glyph count in the middle of a group.
            "f12-count.ttf",
            built(
                5,
                Some(cmap(&[(3, 10, cmap12_13(12, &[(0x41, 0xFFFF_FFFF, 1)]))])),
                Vec::new(),
            ),
        ),
        (
            // A group of 2^31 codes.
            "f8-huge.ttf",
            built(
                3,
                Some(cmap(&[(
                    3,
                    10,
                    cmap8(&is32, &[(0x1000_0000, 0x8FFF_FFFF, 1)]),
                )])),
                Vec::new(),
            ),
        ),
        (
            // 0 to 0xFFFFFFFF to glyph 0, and a group past the count.
            "f13-zero.ttf",
            built(
                3,
                Some(cmap(&[
                    (0, 6, cmap12_13(13, &[(0, 0xFFFF_FFFF, 0)])),
                    (
                        3,
                        10,
                        cmap12_13(13, &[(0x41, 0x42, 2), (0x43, 0xFFFF_FFFF, 3)]),
                    ),
                ])),
                Vec::new(),
            ),
        ),
    ];
    let mut mapped = 0;
    for (name, bytes) in &built_cases {
        let path = write_temp(name, bytes);
        let (problems, cov) = compare(&exe, &path, name);
        std::fs::remove_file(&path).unwrap();
        assert!(cov.charmaps > 0, "{name}: FreeType reads no charmap");
        assert!(problems.is_empty(), "{name}: {}", report(&problems));
        mapped += cov.mapped;
    }
    assert!(mapped > 0);
    let testdata = paths::testdata();
    let fuzzing = "harfbuzz/test/fuzzing/fonts";
    for relative in [
        format!("{fuzzing}/1746cad6bc3fb2b355db50a5af37c9b58d9ad376"),
        format!("{fuzzing}/clusterfuzz-testcase-minimized-hb-raster-fuzzer-6344015149858816"),
        format!("{fuzzing}/375d6ae32a3cbe52fbf81a4e5777e3377675d5a3"),
        "harfbuzz/test/api/fonts/Roboto-Regular.abcAE.ttf".into(),
        "harfbuzz/perf/fonts/Roboto-Regular.ttf".into(),
        "extra-fonts/fonts/source-serif.otf".into(),
        "extra-fonts/fonts/stix-math.otf".into(),
    ] {
        let path = testdata.join(&relative);
        let (problems, cov) = compare(&exe, &path, &relative);
        assert!(cov.charmaps > 0, "{relative}: FreeType reads no charmap");
        assert!(problems.is_empty(), "{relative}: {}", report(&problems));
    }
}

// ------------------------------------------- the upstream tag trees

/// `text` with every run of white space made one space.
fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn adr0104_i1_i2_upstream_declarations_hold_on_the_tag_trees() {
    let testdata = paths::testdata();
    paths::require(&testdata.join("freetype"), "the FreeType source").unwrap();
    // The trees are those of the tags VER-2-15-0 and 15.1.0.
    let lock = std::fs::read_to_string(paths::root().join("testdata.lock")).unwrap();
    assert!(lock.contains(
        "freetype https://github.com/freetype/freetype 37515cf56ba3349656049edbed89ffc6f6466f2d"
    ));
    assert!(lock.contains(
        "harfbuzz https://github.com/harfbuzz/harfbuzz 3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372"
    ));
    let file = |p: &str| squeeze(&std::fs::read_to_string(testdata.join(p)).unwrap());
    let checks: &[(&str, &[&str])] = &[
        (
            "freetype/include/freetype/freetype.h",
            &[
                "FT_Set_Charmap( FT_Face face, FT_CharMap charmap );",
                "FT_Get_Char_Index( FT_Face face, FT_ULong charcode );",
                "FT_Get_First_Char( FT_Face face, FT_UInt *agindex );",
                "FT_Get_Next_Char( FT_Face face, FT_ULong char_code, FT_UInt *agindex );",
            ],
        ),
        (
            "freetype/include/freetype/ftoutln.h",
            &[
                "FT_Outline_Decompose( FT_Outline* outline, const FT_Outline_Funcs* func_interface, void* user );",
            ],
        ),
        (
            "freetype/include/freetype/ftimage.h",
            &["(*FT_Outline_MoveToFunc)( const FT_Vector* to, void* user );"],
        ),
        (
            "freetype/include/freetype/ftmodapi.h",
            &[
                "FT_Property_Set( FT_Library library, const FT_String* module_name, const FT_String* property_name, const void* value );",
            ],
        ),
        (
            "freetype/include/freetype/ftsystem.h",
            &["typedef struct FT_MemoryRec_* FT_Memory;"],
        ),
        (
            "freetype/src/base/ftobjs.c",
            &[
                // FT_Set_Charmap refuses formats 14 and 15.
                "if ( format != 14 && format != 15 ) { face->charmap = cur[0]; return FT_Err_Ok; }",
                // FT_Get_Char_Index: glyphs not below num_glyphs are 0.
                "result = cmap->clazz->char_index( cmap, (FT_UInt32)charcode ); if ( result >= (FT_UInt)face->num_glyphs ) result = 0;",
                // FT_Get_First_Char.
                "gindex = FT_Get_Char_Index( face, 0 ); if ( gindex == 0 ) result = FT_Get_Next_Char( face, 0, &gindex );",
                // FT_Get_Next_Char skips them.
                "gindex = cmap->clazz->char_next( cmap, &code ); } while ( gindex >= (FT_UInt)face->num_glyphs );",
            ],
        ),
        (
            "freetype/src/base/ftoutln.c",
            &["error = func_interface->move_to( &v_start, user ); if ( error ) goto Exit;"],
        ),
        (
            "harfbuzz/src/hb-font.h",
            &["typedef struct hb_font_funcs_t hb_font_funcs_t;"],
        ),
        (
            "harfbuzz/src/hb-paint.h",
            &["typedef struct hb_paint_funcs_t hb_paint_funcs_t;"],
        ),
    ];
    for (path, needles) in checks {
        let text = file(path);
        for needle in *needles {
            assert!(text.contains(needle), "{path}: no `{needle}`");
        }
    }
}
