//! [`ColorIndex`] answers as [`ColorTables`] and the unshared queries do,
//! for every glyph (root ADR 0401).

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;

use build::*;
use sofel_color::{
    ColorIndex, ColorTables, PaintOptions, Palette, Recording, Scratch, glyph_color_format, layers,
};
use sofel_outline::Outlines;
use sofel_outline::font::geom::Color;
use sofel_outline::font::{Font, HbScale};

const RED: [u8; 4] = [0, 0, 255, 255];
const BLUE: [u8; 4] = [255, 0, 0, 255];

fn square(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<u8> {
    simple_glyph(
        &[&[
            Pt::On(x0, y0),
            Pt::On(x0, y1),
            Pt::On(x1, y1),
            Pt::On(x1, y0),
        ]],
        false,
        &[],
    )
}

fn with_child(mut parent: Vec<u8>, child: Vec<u8>) -> Vec<u8> {
    let n = parent.len() as u32;
    parent[1..4].copy_from_slice(&n.to_be_bytes()[1..]);
    parent.extend(child);
    parent
}

fn solid(palette: u16, alpha: i16) -> Vec<u8> {
    Buf::new().u8(2).u16(palette).i16(alpha).done()
}

fn paint_glyph(g: u16) -> Vec<u8> {
    Buf::new().u8(10).u24(0).u16(g).done()
}

fn png_4x4() -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |tag: &[u8; 4], body: &[u8]| {
        png.extend_from_slice(&(body.len() as u32).to_be_bytes());
        png.extend_from_slice(tag);
        png.extend_from_slice(body);
        let mut buf = tag.to_vec();
        buf.extend_from_slice(body);
        png.extend_from_slice(&crc32(&buf).to_be_bytes());
    };
    chunk(b"IHDR", &[0, 0, 0, 4, 0, 0, 0, 4, 8, 6, 0, 0, 0]);
    let mut raw = Vec::new();
    for _ in 0..4 {
        raw.push(0);
        raw.extend_from_slice(&[255, 0, 0, 255].repeat(4));
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in &raw {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    let mut idat = vec![0x78, 0x01, 0x01];
    idat.extend_from_slice(&(raw.len() as u16).to_le_bytes());
    idat.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
    idat.extend_from_slice(&raw);
    idat.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    chunk(b"IDAT", &idat);
    chunk(b"IEND", &[]);
    png
}

fn mixed_color_font(v1_valid: bool) -> Vec<u8> {
    let glyphs = vec![
        Vec::new(),
        square(0, 0, 200, 200),
        square(0, 0, 300, 300),
        square(0, 0, 400, 400),
        square(0, 0, 500, 500),
        square(0, 0, 600, 600),
    ];
    let cpal = cpal(2, &[0, 2], &[RED, BLUE, BLUE, RED], None);
    let paint_v1 = if v1_valid {
        with_child(paint_glyph(1), solid(0, 0x4000))
    } else {
        // Format 4 (PaintLinearGradient) truncated -> v1_fits() is false.
        vec![4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    };
    let clip_box1 = Buf::new().u8(1).i16(10).i16(20).i16(210).i16(220).done();
    let colr = colr_v1(
        &[(2, 0, 2)],
        &[(1, 0), (1, 0xFFFF)],
        &[paint_v1],
        &[(1, 0)],
        &[],
        &[(1, 1, clip_box1)],
    );
    let svg = svg_table(&[(3, 3, b"<svg/>".to_vec())]);
    let png = png_4x4();
    let cbdt_img = Buf::new()
        .u8(4)
        .u8(4)
        .u8(1)
        .u8(4)
        .u8(5)
        .u32(png.len() as u32)
        .bytes(&png)
        .done();
    let mut cbdt = Buf::new().u16(3).u16(0).done();
    cbdt.extend_from_slice(&cbdt_img);
    let sub = index_offsets(1, 17, 4, &[0, cbdt_img.len() as u32]);
    let cblc = cblc(
        3,
        &[SizeSpec {
            ppem_x: 32,
            ppem_y: 32,
            bit_depth: 32,
            start_glyph: 4,
            end_glyph: 4,
            subtables: vec![(4, 4, sub)],
            ..Default::default()
        }],
    );
    let sbix = sbix(
        1,
        &[(
            32,
            72,
            vec![
                None,
                None,
                None,
                None,
                Some((2, 3, *b"png ", png.clone())),
                Some((2, 3, *b"png ", png)),
            ],
        )],
    );
    glyph_font_with(
        &glyphs,
        false,
        false,
        vec![
            (b"COLR", colr),
            (b"CPAL", cpal),
            (b"SVG ", svg),
            (b"CBLC", cblc),
            (b"CBDT", cbdt),
            (b"sbix", sbix),
        ],
    )
}

fn max_u16_color_font() -> Vec<u8> {
    let glyphs = vec![Vec::new(), square(0, 0, 250, 250)];
    let cpal = cpal(1, &[0], &[RED, BLUE], None);
    let paint_max = with_child(paint_glyph(1), solid(0xFFFF, 0x2000));
    let clip_max = Buf::new().u8(1).i16(0).i16(0).i16(250).i16(250).done();
    let colr = colr_v1(
        &[(u16::MAX, 0, 1)],
        &[(1, 0)],
        &[paint_max],
        &[(u16::MAX, 0)],
        &[],
        &[(u16::MAX, u16::MAX, clip_max)],
    );
    glyph_font_with(
        &glyphs,
        false,
        false,
        vec![(b"COLR", colr), (b"CPAL", cpal)],
    )
}

fn check_font(
    bytes: &[u8],
    label: &str,
    glyphs: &[u32],
    option_list: &[PaintOptions<'_>],
) -> usize {
    let font = Font::new(bytes, 0).unwrap();
    let tables = ColorTables::new(&font);
    let index = ColorIndex::new(&tables);
    let outlines = Outlines::new(font.default_instance());
    let mut scratch_a = Scratch::default();
    let mut scratch_b = Scratch::default();
    let scale = HbScale::unscaled(&font);
    let mut seen_layers = 0usize;

    for &g in glyphs {
        assert_eq!(index.format(g), glyph_color_format(&font, g), "{label} {g}");
        assert_eq!(index.format(g), tables.glyph_color_format(g), "{label} {g}");
        let want_layers: Vec<_> = layers(&font, g).collect();
        assert_eq!(
            index.layers(g).collect::<Vec<_>>(),
            want_layers,
            "{label} {g}"
        );
        assert_eq!(index.layer_count(g), want_layers.len(), "{label} {g}");
        assert_eq!(
            index.scaled_glyph_extents(&tables, &outlines, g, &scale, &mut scratch_a),
            tables.scaled_glyph_extents(&outlines, g, &scale, &mut scratch_b),
            "{label} {g}"
        );
        for options in option_list {
            let instance = font.default_instance();
            let (mut got, mut want_paint) = (Recording::new(), Recording::new());
            assert_eq!(
                index.paint(&tables, instance, g, options, &mut scratch_a, &mut got),
                tables.paint(instance, g, options, &mut scratch_b, &mut want_paint),
                "{label} {g}"
            );
            assert_eq!(format!("{got:?}"), format!("{want_paint:?}"), "{label} {g}");
        }
        seen_layers += want_layers.len();
    }
    seen_layers
}

#[test]
fn adr0401_i1_index_matches_tables_for_every_glyph() {
    let custom = [Color::new(10, 20, 30, 255)];
    let options = [
        PaintOptions::default(),
        PaintOptions {
            palette: Palette::Font(1),
            foreground: Color::new(11, 22, 33, 200),
            ppem: 32,
        },
        PaintOptions {
            palette: Palette::Custom(&custom),
            foreground: Color::new(44, 55, 66, 128),
            ppem: 0,
        },
    ];

    // Empty / no-color font.
    let empty_font = glyph_font(&[Vec::new(), square(0, 0, 100, 100)], false, false);
    {
        let font = Font::new(&empty_font, 0).unwrap();
        let tables = ColorTables::new(&font);
        let index = ColorIndex::new(&tables);
        for g in [0u32, 1, 2, 65535, 65536, u32::MAX] {
            assert_eq!(index.format(g), None);
            assert_eq!(index.layer_count(g), 0);
            assert_eq!(index.layers(g).count(), 0);
        }
    }
    check_font(
        &empty_font,
        "empty",
        &[0, 1, 2, 65534, 65535, 65536, u32::MAX],
        &options,
    );

    // Mixed valid COLRv1 + COLRv0 + SVG + CBDT + sbix.
    let mixed_valid = mixed_color_font(true);
    let layers_valid = check_font(
        &mixed_valid,
        "mixed_valid",
        &[0, 1, 2, 3, 4, 5, 6, 65534, 65535, 65536, u32::MAX],
        &options,
    );
    assert!(layers_valid > 0);

    // Invalid COLRv1 table falls back to ColorTables::paint (and COLRv0).
    let mixed_invalid = mixed_color_font(false);
    check_font(
        &mixed_invalid,
        "mixed_invalid",
        &[0, 1, 2, 3, 4, 5, 6, 65534, 65535, 65536, u32::MAX],
        &options,
    );

    // Glyph ID 65535 with COLR records, plus 65536 and u32::MAX out of range.
    let max_u16 = max_u16_color_font();
    let layers_max = check_font(
        &max_u16,
        "max_u16",
        &[0, 1, 2, 65534, 65535, 65536, u32::MAX],
        &options,
    );
    assert_eq!(layers_max, 1);

    // Optional HarfBuzz testdata corpus, gated by SOFEL_REQUIRE_TESTDATA.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/testdata/harfbuzz/test");
    let mut seen = 0;
    for dir in [
        "subset/data/fonts",
        "api/fonts",
        "shape/data/in-house/fonts",
    ] {
        let Ok(files) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            let bytes = std::fs::read(&path).unwrap_or_default();
            let Ok(font) = Font::new(&bytes, 0) else {
                continue;
            };
            let glyphs: Vec<u32> = (0..=font.num_glyphs())
                .chain([65534, 65535, 65536, u32::MAX])
                .collect();
            seen += check_font(&bytes, &path.display().to_string(), &glyphs, &options[..1]);
        }
    }
    assert!(
        seen > 0 || (!root.exists() && std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none()),
        "no color layers in the test fonts at {}; run scripts/fetch-testdata.sh",
        root.display()
    );
}
