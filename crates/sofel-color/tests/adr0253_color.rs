//! ADR 0253 I1, I2: `ColrFitsCache` (16-slot LRU + `Scratch::clear`) and
//! `ColorTables` parity with unshared `sofel-color` APIs.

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
    ColorFormat, ColorTables, PaintCommand, PaintOptions, Painted, Recording, Scratch,
    color_formats, color_formats_with, glyph_color_format, glyph_extents, paint, paint_recording,
};
use sofel_outline::Outlines;
use sofel_outline::font::Font;
use sofel_outline::font::geom::GlyphExtents;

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

fn colrv1_font_bytes(v1_valid: bool) -> Vec<u8> {
    let glyphs = vec![Vec::new(), square(0, 0, 400, 400), square(0, 0, 500, 500)];
    let cpal = cpal(1, &[0], &[RED, BLUE], None);
    let paint1 = if v1_valid {
        with_child(paint_glyph(1), solid(0, 0x4000))
    } else {
        // Format 4 (PaintLinearGradient) truncated to 11 bytes -> Colr::paint() returns None -> v1_fits() = false.
        vec![4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    };
    let colr = colr_v1(&[(2, 0, 1)], &[(1, 1)], &[paint1], &[(2, 0)], &[], &[]);
    glyph_font_with(
        &glyphs,
        false,
        false,
        vec![(b"COLR", colr), (b"CPAL", cpal)],
    )
}

#[test]
fn adr0253_i1_i2_colr_fits_lru_handles_17_fonts_and_clear() {
    let options = PaintOptions::default();
    let mut scratch = Scratch::default();

    // 1. Keep 16 distinct font buffers alive simultaneously, then overwrite font 0 in place
    // with an invalid COLRv1 table of the exact same length (keeping pointer + len identical).
    let mut fonts: Vec<Vec<u8>> = (0..16).map(|_| colrv1_font_bytes(true)).collect();
    for buf in &fonts {
        let font = Font::new(buf, 0).unwrap();
        let mut rec = Recording::new();
        assert_eq!(
            paint_recording(&font, 2, &options, &mut scratch, &mut rec),
            Painted::ColrV1
        );
    }
    let broken = colrv1_font_bytes(false);
    assert_eq!(broken.len(), fonts[0].len());
    fonts[0].copy_from_slice(&broken);

    // Scratch::clear() must invalidate all 16 LRU slots so the overwritten buffer is not misread.
    scratch.clear();
    {
        let font0 = Font::new(&fonts[0], 0).unwrap();
        let mut rec = Recording::new();
        assert_eq!(
            paint_recording(&font0, 2, &options, &mut scratch, &mut rec),
            Painted::ColrV0
        );
    }

    // 2. Eviction after >16 distinct fonts: restore font 0 to valid, warm 16 fonts (0..16),
    // then introduce a 17th font so font 0 is evicted as LRU, then overwrite font 0 to broken
    // without calling clear(): because font 0 was evicted, it must re-check and return ColrV0.
    scratch.clear();
    let valid = colrv1_font_bytes(true);
    fonts[0].copy_from_slice(&valid);
    for buf in &fonts {
        let font = Font::new(buf, 0).unwrap();
        let mut rec = Recording::new();
        assert_eq!(
            paint_recording(&font, 2, &options, &mut scratch, &mut rec),
            Painted::ColrV1
        );
    }
    let font17 = colrv1_font_bytes(true);
    {
        let f17 = Font::new(&font17, 0).unwrap();
        let mut rec = Recording::new();
        assert_eq!(
            paint_recording(&f17, 2, &options, &mut scratch, &mut rec),
            Painted::ColrV1
        );
    }
    fonts[0].copy_from_slice(&broken);
    {
        let font0 = Font::new(&fonts[0], 0).unwrap();
        let mut rec = Recording::new();
        assert_eq!(
            paint_recording(&font0, 2, &options, &mut scratch, &mut rec),
            Painted::ColrV0
        );
    }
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
    // 4x4 RGBA raw scanlines (zlib stored)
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

fn cbdt_and_sbix_font_bytes() -> Vec<u8> {
    let glyphs = vec![
        Vec::new(),
        square(0, 0, 200, 200),
        square(0, 0, 300, 300),
        square(0, 0, 400, 400),
        square(0, 0, 500, 500),
        square(0, 0, 600, 600),
    ];
    let cpal = cpal(1, &[0], &[RED, BLUE], None);
    let paint1 = with_child(paint_glyph(1), solid(0, 0x4000));
    let clip_box1 = Buf::new().u8(1).i16(10).i16(20).i16(210).i16(220).done();
    let colr = colr_v1(
        &[(2, 0, 1)],
        &[(1, 1)],
        &[paint1],
        &[(1, 0)],
        &[],
        &[(1, 1, clip_box1)],
    );
    let svg = svg_table(&[(3, 3, b"<svg/>".to_vec())]);
    let png = png_4x4();
    // CBDT glyph 4 (format 17): SmallGlyphMetrics = [height=4, width=4, bearingX=1, bearingY=4, advance=5]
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
    // sbix glyph 4 and glyph 5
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

#[test]
fn adr0253_i1_color_tables_matches_unshared_api() {
    let bytes = cbdt_and_sbix_font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let tables = ColorTables::new(&font);
    let mut s1 = Scratch::default();
    let mut s2 = Scratch::default();
    let scale = sofel_outline::font::HbScale::unscaled(&font);

    assert_eq!(tables.color_formats(&mut s1), color_formats(&font));
    assert_eq!(
        tables.color_formats(&mut s1),
        color_formats_with(&font, &mut s2)
    );

    let options = PaintOptions::default();
    for g in 0..font.num_glyphs() {
        assert_eq!(
            tables.glyph_color_format(g),
            glyph_color_format(&font, g),
            "glyph_color_format mismatch for glyph {g}"
        );
        assert_eq!(
            tables.scaled_glyph_extents(&outlines, g, &scale, &mut s1),
            glyph_extents(&outlines, g, &mut s2),
            "scaled_glyph_extents mismatch for glyph {g}"
        );
        let mut r1 = Recording::new();
        let mut r2 = Recording::new();
        let p1 = tables.paint(font.default_instance(), g, &options, &mut s1, &mut r1);
        let p2 = paint(&font, g, &options, &mut s2, &mut r2);
        assert_eq!(p1, p2, "painted mismatch for glyph {g}");
        assert_eq!(
            r1.commands(),
            r2.commands(),
            "commands mismatch for glyph {g}"
        );
    }
    // Verify mixed CBDT + sbix glyph 4 detects Cbdt and glyph 5 detects Sbix
    assert_eq!(tables.glyph_color_format(4), Some(ColorFormat::Cbdt));
    assert_eq!(tables.glyph_color_format(5), Some(ColorFormat::Sbix));
    assert_eq!(tables.glyph_color_format(1), Some(ColorFormat::ColrV1));
    assert_eq!(tables.glyph_color_format(2), Some(ColorFormat::ColrV0));
    assert_eq!(tables.glyph_color_format(3), Some(ColorFormat::Svg));
    let _: Option<GlyphExtents> = tables.scaled_glyph_extents(&outlines, 4, &scale, &mut s1);
    let _: &[PaintCommand<'_>] = &[];
}

#[test]
fn adr0439_i5_colr_fits_last_hit_and_v1_tape_specialization_parity() {
    let options = PaintOptions::default();
    let mut scratch = Scratch::default();
    let mut fonts: Vec<Vec<u8>> = (0..18).map(|_| colrv1_font_bytes(true)).collect();
    let broken = colrv1_font_bytes(false);

    // Repeated hits on font[0] then switching across 17 fonts must still evict LRU font[0].
    for buf in [&fonts[0], &fonts[0], &fonts[0]] {
        let font = Font::new(buf, 0).unwrap();
        let mut rec = Recording::new();
        assert_eq!(
            paint_recording(&font, 2, &options, &mut scratch, &mut rec),
            Painted::ColrV1
        );
    }
    for buf in &fonts[1..17] {
        let font = Font::new(buf, 0).unwrap();
        let mut rec = Recording::new();
        assert_eq!(
            paint_recording(&font, 2, &options, &mut scratch, &mut rec),
            Painted::ColrV1
        );
    }
    fonts[0].copy_from_slice(&broken);
    let font0 = Font::new(&fonts[0], 0).unwrap();
    let mut rec = Recording::new();
    assert_eq!(
        paint_recording(&font0, 2, &options, &mut scratch, &mut rec),
        Painted::ColrV0
    );
}
