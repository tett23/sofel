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

use build::{Buf, Pt, colr_v1, cpal, glyph_font_with, sbix, simple_glyph};
use sofel_color::PaintOptions;
use sofel_font::{Font, read::GlyphId};
use sofel_glyph_render::{ColorGlyph, ColorScratch, render_color, render_color_with};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::{BgraImage, Rasterizer};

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

fn paint_transform(
    xx: i32,
    yx: i32,
    xy: i32,
    yy: i32,
    dx: i32,
    dy: i32,
    child: Vec<u8>,
) -> Vec<u8> {
    // Format 12: PaintTransform (format u8, offset24, Affine2x3 offset24)
    let mut t = Buf::new().u8(12).u24(7).u24(7 + child.len() as u32).done();
    t.extend(child);
    t.extend(
        Buf::new()
            .i32(xx)
            .i32(yx)
            .i32(xy)
            .i32(yy)
            .i32(dx)
            .i32(dy)
            .done(),
    );
    t
}

fn color_line(extend: u8, stops: &[(i16, u16, i16)]) -> Vec<u8> {
    let mut b = Buf::new().u8(extend).u16(stops.len() as u16);
    for &(off, pal, alpha) in stops {
        b = b.i16(off).u16(pal).i16(alpha);
    }
    b.done()
}

fn linear_gradient(p0: (i16, i16), p1: (i16, i16), p2: (i16, i16), line: Vec<u8>) -> Vec<u8> {
    let mut b = Buf::new()
        .u8(4)
        .u24(16)
        .i16(p0.0)
        .i16(p0.1)
        .i16(p1.0)
        .i16(p1.1)
        .i16(p2.0)
        .i16(p2.1)
        .done();
    b.extend(line);
    b
}

fn radial_gradient(c0: (i16, i16), r0: u16, c1: (i16, i16), r1: u16, line: Vec<u8>) -> Vec<u8> {
    let mut b = Buf::new()
        .u8(6)
        .u24(16)
        .i16(c0.0)
        .i16(c0.1)
        .u16(r0)
        .i16(c1.0)
        .i16(c1.1)
        .u16(r1)
        .done();
    b.extend(line);
    b
}

fn sweep_gradient(c: (i16, i16), start: i16, end: i16, line: Vec<u8>) -> Vec<u8> {
    let mut b = Buf::new()
        .u8(8)
        .u24(12)
        .i16(c.0)
        .i16(c.1)
        .i16(start)
        .i16(end)
        .done();
    b.extend(line);
    b
}

fn composite(mode: u8, backdrop: Vec<u8>, source: Vec<u8>) -> Vec<u8> {
    let source_off = 8u32;
    let backdrop_off = source_off + source.len() as u32;
    let mut b = Buf::new()
        .u8(32)
        .u24(source_off)
        .u8(mode)
        .u24(backdrop_off)
        .done();
    b.extend(source);
    b.extend(backdrop);
    b
}

fn complex_colrv1_font() -> Vec<u8> {
    let curved = simple_glyph(
        &[
            &[
                Pt::On(50, 50),
                Pt::Off(500, 20),
                Pt::On(900, 120),
                Pt::Off(950, 500),
                Pt::On(800, 880),
                Pt::Off(400, 960),
                Pt::On(120, 820),
                Pt::Off(20, 420),
            ],
            &[
                Pt::On(260, 260),
                Pt::On(260, 620),
                Pt::On(640, 620),
                Pt::On(640, 260),
            ],
        ],
        false,
        &[],
    );
    let tri = simple_glyph(
        &[&[Pt::On(120, 120), Pt::On(780, 180), Pt::On(420, 760)]],
        false,
        &[],
    );
    let empty = Vec::new();
    let glyphs = vec![
        empty.clone(),
        curved,
        tri,
        empty.clone(),
        empty.clone(),
        empty.clone(),
        empty.clone(),
        empty.clone(),
        empty,
    ];

    let stops1 = color_line(
        0,
        &[(0, 0, 0x4000), (0x2000, 1, 0x3000), (0x4000, 2, 0x4000)],
    );
    let stops2 = color_line(1, &[(0, 1, 0x4000), (0x4000, 3, 0x2000)]);
    let stops3 = color_line(2, &[(0, 2, 0x4000), (0x4000, 0, 0x4000)]);

    // Layer paints 0..=3 used by glyph 4 (ColrLayers):
    // 0: PaintComposite(Multiply=23) of rotated/scaled PaintGlyph(1, Linear) over PaintGlyph(2, Radial)
    let rot_linear = paint_transform(
        0x0000_D000,
        0x0000_4000,
        -0x0000_4000,
        0x0000_D000,
        50 << 16,
        30 << 16,
        with_child(
            paint_glyph(1),
            linear_gradient((0, 0), (800, 0), (0, 800), stops1),
        ),
    );
    let layer0 = composite(
        23,
        with_child(
            paint_glyph(2),
            radial_gradient((400, 400), 60, (460, 460), 420, stops2),
        ),
        rot_linear,
    );
    // 1: Sweep gradient clipped by curved glyph 1
    let layer1 = with_child(
        paint_glyph(1),
        sweep_gradient((450, 450), -0x2000, 0x2000, stops3),
    );
    // 2: FillGlyph(2, solid)
    let layer2 = with_child(paint_glyph(2), solid(0, 0x3800));
    // 3: Nested PushClipGlyph(1) -> PaintTransform -> PushClipGlyph(2) -> Fill(Solid)
    let layer3 = with_child(
        paint_glyph(1),
        paint_transform(
            0x0001_0000,
            0,
            0,
            0x0001_0000,
            40 << 16,
            -20 << 16,
            with_child(paint_glyph(2), solid(1, 0x4000)),
        ),
    );

    // Glyph 4: ColrLayers(0..4) with ClipBox
    let p_complex = Buf::new().u8(1).u8(4).u32(0).done();
    // Glyph 5: Simple FillGlyph(2, solid) without ClipBox
    let p_simple = with_child(paint_glyph(2), solid(2, 0x4000));
    // Glyph 6: Empty outline glyph inside PaintGlyph(3)
    let p_empty_outline = with_child(paint_glyph(3), solid(0, 0x4000));
    // Glyph 7: Simple glyph clipped completely outside its clip box
    let p_clipped_out = with_child(paint_glyph(2), solid(1, 0x4000));
    // Glyph 8: Rotated clip box / nested group
    let p_nested_group = composite(
        13,
        with_child(paint_glyph(1), solid(0, 0x3000)),
        paint_transform(
            0x0000_CCCD,
            0x0000_999A,
            -0x0000_999A,
            0x0000_CCCD,
            100 << 16,
            -50 << 16,
            with_child(paint_glyph(2), solid(2, 0x4000)),
        ),
    );

    let colr = colr_v1(
        &[],
        &[],
        &[
            layer0,
            layer1,
            layer2,
            layer3,
            p_complex,
            p_simple,
            p_empty_outline,
            p_clipped_out,
            p_nested_group,
        ],
        &[(4, 4), (5, 5), (6, 6), (7, 7), (8, 8)],
        &[0, 1, 2, 3],
        &[
            (
                4,
                4,
                Buf::new().u8(1).i16(0).i16(0).i16(960).i16(960).done(),
            ),
            (
                7,
                7,
                Buf::new()
                    .u8(1)
                    .i16(5000)
                    .i16(5000)
                    .i16(5200)
                    .i16(5200)
                    .done(),
            ),
            (
                8,
                8,
                Buf::new()
                    .u8(1)
                    .i16(-100)
                    .i16(-100)
                    .i16(1000)
                    .i16(1000)
                    .done(),
            ),
        ],
    );

    let cpal = cpal(
        4,
        &[0],
        &[
            [20, 40, 230, 255],
            [220, 190, 20, 255],
            [40, 200, 90, 255],
            [180, 30, 210, 160],
        ],
        None,
    );

    glyph_font_with(
        &glyphs,
        false,
        false,
        vec![(b"COLR", colr), (b"CPAL", cpal)],
    )
}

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

fn solid_png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |tag: &[u8; 4], body: &[u8]| {
        png.extend_from_slice(&(body.len() as u32).to_be_bytes());
        png.extend_from_slice(tag);
        png.extend_from_slice(body);
        let mut buf = tag.to_vec();
        buf.extend_from_slice(body);
        png.extend_from_slice(&crc32(&buf).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    let mut raw = Vec::new();
    for _ in 0..height {
        raw.push(0);
        for _ in 0..width {
            raw.extend_from_slice(&rgba);
        }
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in &raw {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    let mut idat = vec![0x78, 0x01, 0x01];
    let len = raw.len() as u16;
    idat.extend_from_slice(&len.to_le_bytes());
    idat.extend_from_slice(&(!len).to_le_bytes());
    idat.extend_from_slice(&raw);
    idat.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    chunk(b"IDAT", &idat);
    chunk(b"IEND", &[]);
    png
}

fn sbix_font(rgba: [u8; 4], dim: u32) -> Vec<u8> {
    let png = solid_png(dim, dim, rgba);
    let sbix_tbl = sbix(0, &[(32, 72, vec![None, Some((0, 0, *b"png ", png))])]);
    let tri = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(500, 0), Pt::On(250, 500)]],
        false,
        &[],
    );
    glyph_font_with(&[Vec::new(), tri], false, false, vec![(b"sbix", sbix_tbl)])
}

#[derive(Debug, PartialEq, Eq)]
enum Shot {
    Color(i32, i32, u32, u32, Vec<u8>),
    Gray(i32, i32, u32, u32, Vec<u8>),
}

fn draw_fresh(font: &Font<'_>, glyph: u32, ppem: u16) -> Shot {
    let outlines = Outlines::new(font.default_instance());
    let mut image = BgraImage::default();
    let mut raster = Rasterizer::new();
    match render_color(
        &outlines,
        GlyphId(glyph),
        ppem,
        &PaintOptions::default(),
        &mut Scratch::default(),
        &mut raster,
        &mut image,
    )
    .unwrap()
    {
        ColorGlyph::Color => {
            Shot::Color(image.left, image.top, image.width, image.rows, image.pixels)
        }
        ColorGlyph::Gray(b) => Shot::Gray(b.left, b.top, b.width, b.rows, b.pixels.to_vec()),
    }
}

fn draw_reused(
    font: &Font<'_>,
    glyph: u32,
    ppem: u16,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    raster: &mut Rasterizer,
    image: &mut BgraImage,
) -> Shot {
    let outlines = Outlines::new(font.default_instance());
    match render_color_with(
        &outlines,
        GlyphId(glyph),
        ppem,
        &PaintOptions::default(),
        scratch,
        color,
        raster,
        image,
    )
    .unwrap()
    {
        ColorGlyph::Color => Shot::Color(
            image.left,
            image.top,
            image.width,
            image.rows,
            image.pixels.clone(),
        ),
        ColorGlyph::Gray(b) => Shot::Gray(b.left, b.top, b.width, b.rows, b.pixels.to_vec()),
    }
}

#[test]
fn adr0245_i1_i3_colr_raster_scratch_matches_fresh_across_complex_sequence() {
    let bytes = complex_colrv1_font();
    let font = Font::new(&bytes, 0).unwrap();
    let mut scratch = Scratch::default();
    let mut color = ColorScratch::default();
    let mut raster = Rasterizer::new();
    let mut image = BgraImage::default();

    let sequence = [4u32, 5, 6, 7, 8, 5, 4, 7, 5];
    let mut color_hits = 0usize;
    for ppem in [96u16, 32, 12, 64] {
        for &glyph in &sequence {
            let expected = draw_fresh(&font, glyph, ppem);
            let actual = draw_reused(
                &font,
                glyph,
                ppem,
                &mut scratch,
                &mut color,
                &mut raster,
                &mut image,
            );
            assert_eq!(actual, expected, "glyph={glyph} ppem={ppem}");
            if let Shot::Color(_, _, w, h, ref px) = actual
                && w > 0
                && h > 0
                && px.iter().any(|&b| b != 0)
            {
                color_hits += 1;
            }
        }
    }
    assert!(
        color_hits >= 16,
        "too few non-empty color glyphs: {color_hits}"
    );
}

#[test]
fn adr0245_i4_image_command_with_reused_color_scratch_leaves_no_lifetime() {
    let mut scratch = Scratch::default();
    let mut color = ColorScratch::default();
    let mut raster = Rasterizer::new();
    let mut image = BgraImage::default();

    let expected_first = {
        let font_bytes = sbix_font([240, 40, 20, 255], 4);
        let font = Font::new(&font_bytes, 0).unwrap();
        let expected = draw_fresh(&font, 1, 32);
        let actual = draw_reused(
            &font,
            1,
            32,
            &mut scratch,
            &mut color,
            &mut raster,
            &mut image,
        );
        assert_eq!(actual, expected);
        expected
    };
    color.clear();

    // `font_bytes` above is already dropped; reuse the exact same `ColorScratch`
    // for a second borrowed `Image<'a>` font, then a COLRv1 font, then a third `Image<'a>`.
    {
        let font_bytes_2 = sbix_font([10, 200, 120, 180], 6);
        let font_2 = Font::new(&font_bytes_2, 0).unwrap();
        let expected_2 = draw_fresh(&font_2, 1, 64);
        assert_ne!(expected_2, expected_first);
        let actual_2 = draw_reused(
            &font_2,
            1,
            64,
            &mut scratch,
            &mut color,
            &mut raster,
            &mut image,
        );
        assert_eq!(actual_2, expected_2);
    }
    color.clear();

    {
        let colr_bytes = complex_colrv1_font();
        let colr_font = Font::new(&colr_bytes, 0).unwrap();
        let expected_colr = draw_fresh(&colr_font, 4, 32);
        let actual_colr = draw_reused(
            &colr_font,
            4,
            32,
            &mut scratch,
            &mut color,
            &mut raster,
            &mut image,
        );
        assert_eq!(actual_colr, expected_colr);
    }
}
