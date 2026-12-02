//! Common face operations over the real legacy corpus (root ADR 0100).
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use sofel_bitmap::strikes;
use sofel_conformance::paths;
use sofel_font::FaceData;
use sofel_font::read::GlyphId;
use sofel_glyph_render::render_face;
use sofel_outline::Scratch;
use sofel_raster::Rasterizer;

#[path = "../../sofel-cli/tests/support/pfr.rs"]
#[allow(dead_code)]
mod pfr_fixture;

#[test]
fn adr0100_i1_i2_real_legacy_face_counts_and_unicode_maps() {
    for name in [
        "cmr10.pfb",
        "spleen-8x16.bdf",
        "spleen-8x16.pcf",
        "spleen-8x16.fon",
        "spleen-8x16.dfont",
        "spleen-8x16.woff",
        "spleen-8x16.woff2",
    ] {
        if name.ends_with(".woff2") && std::env::var_os("SOFEL_FT_BROTLI_DUMP").is_none() {
            continue;
        }
        let path = paths::testdata().join("extra-fonts/fonts").join(name);
        let bytes = sofel_container::unwrap(&std::fs::read(&path).unwrap(), 0x7fff_ffff).unwrap();
        let data = FaceData::new(&bytes).unwrap();
        let dump_command = if name.ends_with(".woff2") {
            std::env::var_os("SOFEL_FT_BROTLI_DUMP")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(paths::ft_dump)
        } else {
            paths::ft_dump()
        };
        let output = Command::new(dump_command).arg(&path).output().unwrap();
        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let dump = String::from_utf8(output.stdout).unwrap();
        let mut face_count = 0;
        let mut unicode_map = false;
        let mut opened = None;
        for line in dump.lines() {
            let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
            match fields.as_slice() {
                ["face", index] => {
                    let index = index.parse::<u32>().unwrap();
                    assert_eq!(index, face_count, "{name}");
                    face_count += 1;
                    opened = Some(data.open(index).unwrap());
                }
                ["num_glyphs", count] => {
                    assert_eq!(
                        opened.as_ref().unwrap().as_face().glyph_count(),
                        count.parse::<u32>().unwrap(),
                        "{name}"
                    );
                }
                ["cmap", platform, encoding, _] => {
                    unicode_map =
                        *platform == "0" || (*platform == "3" && matches!(*encoding, "1" | "10"));
                }
                ["map", codepoint, glyph] if unicode_map => {
                    assert_eq!(
                        opened
                            .as_ref()
                            .unwrap()
                            .as_face()
                            .nominal_glyph(codepoint.parse().unwrap())
                            .map(|g| g.0),
                        Some(glyph.parse().unwrap()),
                        "{name}: {line}"
                    );
                }
                _ => {}
            }
        }
        assert_eq!(data.face_count().unwrap(), face_count, "{name}");
        assert!(data.open(face_count).is_err(), "{name}");
    }
}

#[test]
fn adr0100_i1_i2_real_bitmap_and_type1_advances() {
    for (name, ppem, upem, raw_pixels) in [
        ("spleen-8x16.bdf", 16u16, 0u16, true),
        ("spleen-8x16.pcf", 16, 0, true),
        ("cmr10.pfb", 20, 1000, false),
        ("spleen-8x16.woff", 16, 1024, false),
        ("spleen-8x16.woff2", 16, 1024, false),
    ] {
        if name.ends_with(".woff2") && std::env::var_os("SOFEL_FT_BROTLI_DUMP").is_none() {
            continue;
        }
        let path = paths::testdata().join("extra-fonts/fonts").join(name);
        let data = FaceData::new(
            &sofel_container::unwrap(&std::fs::read(&path).unwrap(), 0x7fff_ffff).unwrap(),
        )
        .unwrap();
        let opened = data.open(0).unwrap();
        let face = opened.as_face();
        let dump = if name.ends_with(".woff2") {
            std::env::var_os("SOFEL_FT_BROTLI_DUMP")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(paths::ft_dump)
        } else {
            paths::ft_dump()
        };
        let output = Command::new(dump).arg(&path).output().unwrap();
        assert!(output.status.success(), "{name}");
        let text = String::from_utf8(output.stdout).unwrap();
        let mut checked = 0;
        for line in text.lines() {
            let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
            if let ["advance", id, raw] = fields.as_slice() {
                let id = id.parse::<u32>().unwrap();
                let raw = raw.parse::<i32>().unwrap();
                let expected = if !raw_pixels {
                    let scale = sofel_geom::div_fix(i32::from(ppem) * 64, i32::from(upem));
                    sofel_geom::mul_fix(raw, scale)
                } else {
                    raw
                };
                assert_eq!(
                    face.h_advance(GlyphId(id), ppem, None),
                    Ok(expected),
                    "{name}: {line}"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, face.glyph_count(), "{name}");
    }
}

#[test]
fn adr0100_i2_real_type1_all_afm_and_pfm_pairs_match_freetype() {
    let path = paths::testdata().join("extra-fonts/fonts/cmr10.pfb");
    let bytes = sofel_container::unwrap(&std::fs::read(&path).unwrap(), 0x7fff_ffff).unwrap();
    let data = FaceData::new(&bytes).unwrap();
    let mut checked = 0;
    for extension in ["afm", "pfm"] {
        let attachment = path.with_extension(extension);
        let metrics = std::fs::read(&attachment).unwrap();
        let mut opened = data.open(0).unwrap();
        if extension == "afm" {
            opened.attach_afm(&metrics).unwrap();
        } else {
            opened.attach_pfm(&metrics).unwrap();
        }
        let output = Command::new(paths::ft_dump())
            .arg("--legacy-kerning")
            .arg(&path)
            .arg(&attachment)
            .output()
            .unwrap();
        assert!(output.status.success(), "{extension}");
        let pairs = String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .filter_map(|line| {
                let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
                let ["kern", left, right, x, y] = fields.as_slice() else {
                    return None;
                };
                Some((
                    (left.parse::<u32>().unwrap(), right.parse::<u32>().unwrap()),
                    (x.parse::<i32>().unwrap(), y.parse::<i32>().unwrap()),
                ))
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(pairs.len(), 181, "{extension}");
        let face = opened.as_face();
        let scale = sofel_geom::div_fix(20 * 64, 1000);
        for left in 0..face.glyph_count() {
            for right in 0..face.glyph_count() {
                let (x, y) = pairs.get(&(left, right)).copied().unwrap_or((0, 0));
                assert_eq!(
                    face.kerning(GlyphId(left), GlyphId(right), 20, None),
                    Ok((sofel_geom::mul_fix(x, scale), sofel_geom::mul_fix(y, scale))),
                    "{extension}: {left}/{right}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 2 * 132 * 132);
}

#[test]
fn adr0100_i2_pfr_nonzero_pair_matches_freetype() {
    let bytes = pfr_fixture::with_kerning();
    let data = FaceData::new(&bytes).unwrap();
    let opened = data.open(0).unwrap();
    let face = opened.as_face();
    let path = std::env::temp_dir().join(format!("sofel-pfr-kern-{}.pfr", std::process::id()));
    std::fs::write(&path, &bytes).unwrap();
    let output = Command::new(paths::ft_dump())
        .arg("--legacy-kerning")
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lines = String::from_utf8(output.stdout).unwrap();
    let pairs = lines
        .lines()
        .filter(|line| line.starts_with("kern "))
        .collect::<Vec<_>>();
    assert_eq!(pairs.len(), 1, "{lines}");
    let fields = pairs
        .first()
        .unwrap()
        .split_ascii_whitespace()
        .collect::<Vec<_>>();
    assert_eq!(fields.get(..3), Some(&["kern", "1", "1"][..]));
    let raw = fields.get(3).unwrap().parse::<i32>().unwrap();
    assert_eq!(raw, -120);
    assert_eq!(fields.get(4), Some(&"0"));
    let scale = sofel_geom::div_fix(20 * 64, 1000);
    assert_eq!(
        face.kerning(GlyphId(1), GlyphId(1), 20, None),
        Ok((sofel_geom::mul_fix(raw, scale), 0))
    );
}

#[test]
fn adr0100_i1_i2_real_sfnt_fixed_strike_advances() -> Result<(), &'static str> {
    for name in ["spleen-8x16.dfont", "color-noto-cbdt.ttf", "color-sbix.ttf"] {
        let path = paths::testdata().join("extra-fonts/fonts").join(name);
        let bytes = sofel_container::unwrap(&std::fs::read(&path).unwrap(), 0x7fff_ffff).unwrap();
        let data = FaceData::new(&bytes).unwrap();
        let opened = data.open(0).unwrap();
        let face = opened.as_face();
        let font = match face {
            sofel_font::Face::Sfnt(font) => font,
            _ => return Err("sfnt expected"),
        };
        let sizes = strikes(font).collect::<Vec<_>>();
        assert_eq!(
            face.strike_count(),
            u32::try_from(sizes.len()).unwrap(),
            "{name}"
        );
        if name.ends_with("cbdt.ttf") {
            let first = sizes.first().unwrap();
            let mut scratch = Scratch::default();
            let mut raster = Rasterizer::new();
            let missing = render_face(
                face,
                GlyphId(0),
                first.x_ppem,
                Some(0),
                &mut scratch,
                &mut raster,
            )
            .unwrap();
            assert_eq!((missing.width, missing.rows), (0, 0), "{name}");
        }
        let output = Command::new(paths::ft_dump())
            .arg("--sbit")
            .arg(&path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{name}");
        let text = String::from_utf8(output.stdout).unwrap();
        let mut index = None;
        let mut checked = 0;
        for line in text.lines() {
            let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
            match fields.as_slice() {
                ["size", raw] => index = Some(raw.parse::<u32>().unwrap()),
                ["glyph", glyph, "0", _, _, _, _, _, _, advance, ..] => {
                    let index = index.unwrap();
                    let strike = sizes.get(usize::try_from(index).unwrap()).unwrap();
                    let ppem = strike.x_ppem;
                    if ppem != strike.y_ppem {
                        continue;
                    }
                    assert_eq!(
                        face.h_advance(GlyphId(glyph.parse().unwrap()), ppem, Some(index)),
                        Ok(advance.parse::<i32>().unwrap()),
                        "{name}: {line}"
                    );
                    checked += 1;
                }
                _ => {}
            }
        }
        assert_eq!(
            checked,
            if name.ends_with(".dfont") {
                1021
            } else if name.ends_with("cbdt.ttf") {
                42
            } else {
                19
            },
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn adr0100_i2_real_sfnt_fixed_strike_images_match_freetype() -> Result<(), &'static str> {
    let mut checked = 0;
    let png_dump = std::env::var_os("SOFEL_FT_PNG_DUMP");
    for name in ["spleen-8x16.dfont", "color-noto-cbdt.ttf", "color-sbix.ttf"] {
        if name.ends_with(".ttf") && png_dump.is_none() {
            continue;
        }
        let path = paths::testdata().join("extra-fonts/fonts").join(name);
        let bytes = sofel_container::unwrap(&std::fs::read(&path).unwrap(), 0x7fff_ffff).unwrap();
        let data = FaceData::new(&bytes).unwrap();
        let opened = data.open(0).unwrap();
        let face = opened.as_face();
        let sofel_font::Face::Sfnt(font) = face else {
            return Err("sfnt expected");
        };
        let sizes = strikes(font).collect::<Vec<_>>();
        let dump = if name.ends_with(".ttf") {
            std::path::PathBuf::from(png_dump.as_ref().unwrap())
        } else {
            paths::ft_dump()
        };
        let mut child = Command::new(dump)
            .arg("--sbit")
            .arg(&path)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut strike_index = None;
        let mut image_count = 0;
        while let Some(line) = lines.next() {
            let line = line.unwrap();
            let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
            match fields.as_slice() {
                ["size", raw] => strike_index = Some(raw.parse::<u32>().unwrap()),
                ["glyph", glyph, "0", left, top, width, rows, pitch, mode, ..] => {
                    let index = strike_index.unwrap();
                    let strike = sizes.get(usize::try_from(index).unwrap()).unwrap();
                    let width = width.parse::<usize>().unwrap();
                    let rows = rows.parse::<usize>().unwrap();
                    let pitch = pitch.parse::<usize>().unwrap();
                    let mode = mode.parse::<u8>().unwrap();
                    let raw = (0..rows)
                        .map(|_| {
                            let row = lines.next().unwrap().unwrap();
                            assert_eq!(row.len(), pitch * 2, "{name}: {line}");
                            (0..pitch)
                                .map(|x| u8::from_str_radix(&row[x * 2..x * 2 + 2], 16).unwrap())
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>();
                    if strike.x_ppem != strike.y_ppem
                        || sofel_bitmap::glyph_bitmap(font, strike, glyph.parse().unwrap())
                            .is_none()
                    {
                        continue;
                    }
                    let mut scratch = Scratch::default();
                    let mut raster = Rasterizer::new();
                    let image = render_face(
                        face,
                        GlyphId(glyph.parse().unwrap()),
                        strike.x_ppem,
                        Some(index),
                        &mut scratch,
                        &mut raster,
                    )
                    .unwrap();
                    assert_eq!(
                        (image.left, image.top),
                        (left.parse().unwrap(), top.parse().unwrap()),
                        "{name}: {line}"
                    );
                    assert_eq!(
                        (image.width as usize, image.rows as usize),
                        (width, rows),
                        "{name}: {line}"
                    );
                    assert!(matches!(mode, 1 | 2 | 3 | 4 | 7), "{name}: {line}");
                    let expected = raw
                        .iter()
                        .flat_map(|row| {
                            (0..width).map(move |x| match mode {
                                1 | 3 | 4 => {
                                    let bits = if mode == 1 { 1 } else { 1usize << (mode - 2) };
                                    let mask = (1u8 << bits) - 1;
                                    let bit = x * bits;
                                    ((row.get(bit / 8).copied().unwrap() >> (8 - bits - bit % 8))
                                        & mask)
                                        * (255 / mask)
                                }
                                2 => row.get(x).copied().unwrap(),
                                7 => row.get(x * 4 + 3).copied().unwrap(),
                                _ => 0,
                            })
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(image.pixels, expected, "{name}: {line}");
                    checked += 1;
                    image_count += 1;
                }
                _ => {}
            }
        }
        assert!(child.wait().unwrap().success(), "{name}");
        let expected = match name {
            "spleen-8x16.dfont" => 1021,
            "color-noto-cbdt.ttf" => 3837,
            "color-sbix.ttf" => 9,
            _ => return Err("unexpected font"),
        };
        assert_eq!(image_count, expected, "{name}");
    }
    assert_eq!(checked, if png_dump.is_some() { 4867 } else { 1021 });
    Ok(())
}

#[test]
fn adr0100_i1_i2_type42_has_no_public_fixed_strikes() {
    let path = paths::testdata().join("extra-fonts/fonts/color-sbix.ttf");
    let bytes = sofel_container::unwrap(&std::fs::read(&path).unwrap(), 0x7fff_ffff).unwrap();
    let data = FaceData::new(&bytes).unwrap();
    let opened = data.open(0).unwrap();
    let sofel_font::Face::Sfnt(font) = opened.as_face() else {
        return;
    };
    let strike = strikes(font).next().unwrap();
    let ids = (0..font.num_glyphs())
        .filter(|&glyph| sofel_bitmap::glyph_bitmap(font, &strike, glyph).is_some())
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 9);
    let count = u16::from_be_bytes(bytes.get(4..6).unwrap().try_into().unwrap());
    let tables = (0..usize::from(count))
        .map(|index| {
            let at = 12 + index * 16;
            let tag = sofel_read::Tag::new(bytes.get(at..at + 4).unwrap().try_into().unwrap());
            (tag, font.table(tag).unwrap())
        })
        .collect::<Vec<_>>();
    let packed = sofel_write::build_sfnt(&tables).unwrap();
    let hex = packed
        .chunks(32_760)
        .map(|chunk| {
            format!(
                "<{}>\n",
                chunk
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            )
        })
        .collect::<String>();
    let chars = ids
        .iter()
        .map(|id| format!("/G{id} {id} def\n"))
        .collect::<String>();
    let wrapper = format!(
        "%!PS-TrueTypeFont-1.0\n/FontName /TestSbix def\n/FontType 42 def\n/FontMatrix [1 0 0 1 0 0] def\n/FontBBox [0 0 1000 1000] def\n/PaintType 0 def\n/Encoding StandardEncoding def\n/CharStrings {} dict dup begin\n/.notdef 0 def\n{chars}end readonly def\n/sfnts [\n{hex}] def\n",
        ids.len() + 1
    );
    let wrapped = FaceData::new(wrapper.as_bytes()).unwrap();
    let opened = wrapped.open(0).unwrap();
    let outer = opened.as_face();
    assert_eq!(outer.glyph_count(), 10);
    assert_eq!(outer.strike_count(), 0);
    assert_eq!(outer.strike(0), None);
    let inner_data = FaceData::new(&packed).unwrap();
    let inner_opened = inner_data.open(0).unwrap();
    let inner = inner_opened.as_face();
    for (outer_index, inner_glyph) in std::iter::once(0).chain(ids.iter().copied()).enumerate() {
        let outer_id = GlyphId(u32::try_from(outer_index).unwrap());
        let inner_id = GlyphId(inner_glyph);
        assert!(outer.h_advance(outer_id, 109, Some(0)).is_err());
        assert!(inner.h_advance(inner_id, 109, Some(0)).is_ok());
        let mut a = Scratch::default();
        let mut ra = Rasterizer::new();
        assert!(render_face(outer, outer_id, 109, Some(0), &mut a, &mut ra).is_err());
    }
    // FreeType's Type42 parser checks the remaining source length after sfnts.
    let mut ft_wrapper = wrapper;
    ft_wrapper.extend(std::iter::repeat_n(' ', packed.len() * 3));
    let path = std::env::temp_dir().join(format!(
        "sofel-common-type42-sbix-{}.t42",
        std::process::id()
    ));
    std::fs::write(&path, ft_wrapper).unwrap();
    let output = Command::new(paths::ft_dump())
        .arg("--sbit")
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"face 0\nend\n");
}

const BARE_CFF: &[u8] = &[
    1, 0, 4, 4, 0, 1, 1, 1, 2, b'A', 0, 1, 1, 1, 3, 160, 17, 0, 0, 0, 0, 0, 2, 1, 1, 2, 14, 14,
    248, 136, 239, 239, 21, 239, 139, 5, 139, 239, 5, 14,
];

/// The synthetic inputs for formats the real corpus lacks (root ADR 0100 A1).
fn synthetic_outline_inputs() -> Vec<(&'static str, Vec<u8>)> {
    let mut cid = b"%!PS-Adobe-3.0 Resource-CIDFont\n\
/CIDFontName /TestCID def\n/CIDFontType 0 def\n\
/Registry (Adobe) def\n/Ordering (Identity) def\n/Supplement 0 def\n\
/CIDCount 1 def\n/FDBytes 1 def\n/GDBytes 2 def\n/CIDMapOffset 0 def\n\
/FDArray 1 array\n%ADOBeginFontDict\n\
dup 0 10 dict begin\n/FontName /TestCID def\n/FontType 1 def\n\
/FontMatrix [0.001 0 0 0.001 0 0] def\n\
/Private 1 dict begin /lenIV -1 def end\n\
end put\n%ADOEndFontDict\ndef\n(Binary) 24 StartData\n"
        .to_vec();
    cid.extend_from_slice(&[
        0, 0, 6, 0, 0, 24, 139, 248, 136, 13, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 39, 5, 9,
        14,
    ]);
    let mut cef =
        b"OTTO\x00\x02\x00\x20\x00\x01\x00\x00CFF \x00\x00\x00\x00\x00\x00\x00\x2c".to_vec();
    cef.extend_from_slice(&u32::try_from(BARE_CFF.len()).unwrap().to_be_bytes());
    cef.extend_from_slice(b"cmap\x00\x00\x00\x00\x00\x00\x00\x54\x00\x00\x00\x18");
    cef.extend_from_slice(BARE_CFF);
    cef.resize(84, 0);
    cef.extend_from_slice(&[
        0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12, 0, 6, 0, 12, 0, 0, 0, 65, 0, 1, 0, 1,
    ]);
    // A Type 42 wrapper around a real TrueType font, one CharStrings entry
    // per glyph, padded for FreeType's remaining-length check.
    let inner = std::fs::read(paths::testdata().join("extra-fonts/fonts/color-svg.ttf")).unwrap();
    let glyphs = sofel_font::Font::new(&inner, 0).unwrap().num_glyphs();
    let chars = (1..glyphs)
        .map(|id| format!("/G{id} {id} def\n"))
        .collect::<String>();
    let hex = inner
        .chunks(32_760)
        .map(|chunk| {
            format!(
                "<{}>\n",
                chunk.iter().map(|b| format!("{b:02x}")).collect::<String>()
            )
        })
        .collect::<String>();
    let mut type42 = format!(
        "%!PS-TrueTypeFont-1.0\n/FontName /TestOutline def\n/FontType 42 def\n/FontMatrix [1 0 0 1 0 0] def\n/FontBBox [0 0 1000 1000] def\n/PaintType 0 def\n/Encoding StandardEncoding def\n/CharStrings {glyphs} dict dup begin\n/.notdef 0 def\n{chars}end readonly def\n/sfnts [\n{hex}] def\n"
    )
    .into_bytes();
    type42.extend(std::iter::repeat_n(b' ', inner.len().saturating_mul(3)));
    vec![
        ("synthetic.cff", BARE_CFF.to_vec()),
        ("synthetic-cef.otf", cef),
        ("synthetic.cid", cid),
        ("synthetic.t42", type42),
        ("triangle.pfr", pfr_fixture::triangle()),
        ("kerning.pfr", pfr_fixture::with_kerning()),
        ("bitmap.pfr", pfr_fixture::bitmap_only()),
    ]
}

/// The lines of one glyph drawn through the common face, in the form of
/// `ft-dump --outline`.
fn common_outline_lines(
    face: sofel_font::Face<'_>,
    glyph: u32,
    ppem: u16,
    scratch: &mut Scratch,
) -> Vec<String> {
    use sofel_geom::{Command as PathCommand, FnPen};
    let mut lines = Vec::new();
    let result = sofel_glyph_render::draw_face_outline(
        face,
        GlyphId(glyph),
        ppem,
        scratch,
        &mut FnPen(|c| {
            lines.push(match c {
                PathCommand::MoveTo(p) => format!("M {} {}", p.x, p.y),
                PathCommand::LineTo(p) => format!("L {} {}", p.x, p.y),
                PathCommand::QuadTo(c, p) => format!("Q {} {} {} {}", c.x, c.y, p.x, p.y),
                PathCommand::CubicTo(a, b, p) => {
                    format!("C {} {} {} {} {} {}", a.x, a.y, b.x, b.y, p.x, p.y)
                }
                PathCommand::Close => "Z".to_string(),
            });
        }),
    );
    match result {
        Ok(info) => {
            lines.push(format!("overlap {}", u8::from(info.overlap)));
            let b = info.cbox;
            lines.push(format!(
                "cbox {} {} {} {}",
                b.x_min, b.y_min, b.x_max, b.y_max
            ));
        }
        Err(_) => {
            lines.clear();
            lines.push("error".to_string());
        }
    }
    lines
}

/// FreeType reference: `ft-dump --outline PPEM`, which loads every glyph of
/// every face with `FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP` after
/// `FT_Set_Pixel_Sizes(face, 0, PPEM)` and prints 26.6 pixel coordinates.
#[test]
fn adr0100_i1_i2_common_face_outlines_match_freetype() {
    let dir = std::env::temp_dir().join(format!("sofel-common-outline-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut inputs = Vec::new();
    for name in [
        "cmr10.pfb",
        "spleen-8x16.bdf",
        "spleen-8x16.pcf",
        "spleen-8x16.fon",
        "spleen-8x16.dfont",
        "spleen-8x16.woff",
        "spleen-8x16.woff2",
    ] {
        if name.ends_with(".woff2") && std::env::var_os("SOFEL_FT_BROTLI_DUMP").is_none() {
            continue;
        }
        inputs.push((name, paths::testdata().join("extra-fonts/fonts").join(name)));
    }
    for (name, bytes) in synthetic_outline_inputs() {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        inputs.push((name, path));
    }
    let mut checked = BTreeMap::<&str, usize>::new();
    let mut drawn = BTreeMap::<&str, usize>::new();
    let mut scratch = Scratch::default();
    for (name, path) in &inputs {
        let bytes = sofel_container::unwrap(&std::fs::read(path).unwrap(), 0x7fff_ffff).unwrap();
        let data = FaceData::new(&bytes).unwrap();
        let dump = if name.ends_with(".woff2") {
            std::env::var_os("SOFEL_FT_BROTLI_DUMP")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(paths::ft_dump)
        } else {
            paths::ft_dump()
        };
        for ppem in [1u16, 8, 20, 72] {
            let output = Command::new(&dump)
                .args(["--outline", &ppem.to_string()])
                .arg(path)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let faces =
                sofel_conformance::outline::parse(&String::from_utf8(output.stdout).unwrap())
                    .unwrap();
            assert_eq!(
                u32::try_from(faces.len()).unwrap(),
                data.face_count().unwrap(),
                "{name}"
            );
            for (index, expected) in faces {
                let opened = data.open(index).unwrap();
                let face = opened.as_face();
                if expected.error {
                    // FT_Set_Pixel_Sizes rejects a size no fixed strike has;
                    // no outline exists at that size.
                    for glyph in 0..face.glyph_count() {
                        assert_eq!(
                            common_outline_lines(face, glyph, ppem, &mut scratch),
                            ["error"],
                            "{name}/{index}/{glyph} ppem {ppem}"
                        );
                        *checked.entry(name).or_default() += 1;
                    }
                    continue;
                }
                assert_eq!(expected.num_glyphs, face.glyph_count(), "{name}/{index}");
                assert_eq!(
                    u32::try_from(expected.glyphs.len()).unwrap(),
                    face.glyph_count(),
                    "{name}/{index}"
                );
                for (glyph, lines) in expected.glyphs {
                    assert_eq!(
                        common_outline_lines(face, glyph, ppem, &mut scratch),
                        lines,
                        "{name}/{index}/{glyph} ppem {ppem}"
                    );
                    *checked.entry(name).or_default() += 1;
                    if lines.iter().any(|line| line.starts_with('M')) {
                        *drawn.entry(name).or_default() += 1;
                    }
                }
                // Out-of-range glyphs fail instead of drawing another glyph.
                assert_eq!(
                    common_outline_lines(face, face.glyph_count(), ppem, &mut scratch),
                    ["error"],
                    "{name}/{index}"
                );
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    eprintln!("checked {checked:?}\ndrawn {drawn:?}");
    for (name, _) in &inputs {
        assert!(checked.get(name).copied().unwrap_or(0) > 0, "{name}");
    }
    // Every outline format draws contours; the fixed-only ones draw none.
    for name in [
        "cmr10.pfb",
        "synthetic.cff",
        "synthetic-cef.otf",
        "synthetic.cid",
        "synthetic.t42",
        "triangle.pfr",
        "kerning.pfr",
    ] {
        assert!(drawn.get(name).copied().unwrap_or(0) > 0, "{name}");
    }
}
