#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[path = "../../sofel-shape/tests/support/mod.rs"]
mod support;

use support::build::{
    Buf, HeadSpec, Pt, SizeSpec, cblc, cmap, cmap12_13, colr_v0, colr_v1, cpal, glyf_loca,
    glyph_font_with, head, hhea, hmtx, index_offsets, maxp05, sbix, sfnt, simple_glyph, svg_table,
};
use support::{ligature_subst, lookup, pair_pos, simple_layout};

use sofel_color::{PaintOptions, Palette};
use sofel_font::geom::Color;
use sofel_font::read::GlyphId;
use sofel_font::{Face, Font, HbScale};
use sofel_glyph_render::{
    ColorScratch, FaceImage, RenderError, RenderedImage, TextImageError, compose_color_glyphs,
    compose_gray_glyphs, render_bitmap_strike, render_glyph_color, render_glyph_color_into,
    render_loaded, render_text_color, render_text_color_with, render_text_gray_face,
    render_text_gray_sfnt, render_text_gray_sfnt_auto_hinted,
    render_text_gray_sfnt_auto_hinted_with, render_text_gray_sfnt_with,
};
use sofel_outline::{
    AutoHintCache, HintMode, HintProperties, HintTarget, OutlineError, Outlines, Scratch,
};
use sofel_raster::{Rasterizer, RgbaImage};
use sofel_shape::{
    Direction, GlyphBuffer, ResolvedProperties, Scale, Script, SegmentProperties, ShapePlan,
    UnicodeBuffer, shape_with_extents,
};

fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }
    fn adler32(bytes: &[u8]) -> u32 {
        let mut s1 = 1u32;
        let mut s2 = 0u32;
        for &b in bytes {
            s1 = (s1 + u32::from(b)) % 65521;
            s2 = (s2 + s1) % 65521;
        }
        (s2 << 16) | s1
    }
    fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(body);
        let mut buf = Vec::with_capacity(4 + body.len());
        buf.extend_from_slice(tag);
        buf.extend_from_slice(body);
        out.extend_from_slice(&crc32(&buf).to_be_bytes());
    }

    let mut raw = Vec::with_capacity((height as usize) * (1 + (width as usize) * 4));
    for row in rgba.chunks_exact((width as usize) * 4) {
        raw.push(0); // filter None
        raw.extend_from_slice(row);
    }
    assert!(raw.len() <= u16::MAX as usize);
    let len = raw.len() as u16;
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend_from_slice(&len.to_le_bytes());
    zlib.extend_from_slice(&(!len).to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn rect_glyph(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<u8> {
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

fn legacy_compose_gray(
    glyphs: &GlyphBuffer,
    mut render: impl FnMut(GlyphId) -> FaceImage,
) -> (u32, u32, Vec<u8>) {
    let round_26_6 = |v: i64| v.saturating_add(32).div_euclid(64);
    let ceil_26_6 = |v: i64| v.saturating_add(63).div_euclid(64);
    let blend = |dst: u8, src: u8| -> u8 {
        let d = u16::from(dst);
        let s = u16::from(src);
        let remain = 255u16.saturating_sub(s);
        let under = d.saturating_mul(remain).saturating_add(127) / 255;
        u8::try_from(s.saturating_add(under)).unwrap_or(255)
    };
    let mut placed = Vec::new();
    let (mut pen_x, mut pen_y) = (0i64, 0i64);
    let (mut x_min, mut x_max) = (0i64, 0i64);
    let (mut y_min, mut y_max) = (0i64, 0i64);
    let mut has_ink = false;
    for (info, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
        let img = render(GlyphId(info.glyph));
        let left = round_26_6(pen_x + i64::from(pos.x_offset)) + i64::from(img.left);
        let top = round_26_6(pen_y + i64::from(pos.y_offset)) + i64::from(img.top);
        if img.width != 0 && img.rows != 0 {
            let right = left + i64::from(img.width);
            let bottom = top - i64::from(img.rows);
            x_min = x_min.min(left);
            x_max = x_max.max(right);
            if has_ink {
                y_min = y_min.min(bottom);
                y_max = y_max.max(top);
            } else {
                y_min = bottom;
                y_max = top;
            }
            has_ink = true;
            placed.push((left, top, img));
        }
        pen_x += i64::from(pos.x_advance);
        pen_y += i64::from(pos.y_advance);
    }
    x_min = x_min.min(pen_x.div_euclid(64));
    x_max = x_max.max(ceil_26_6(pen_x));
    let width = (x_max - x_min).max(1) as usize;
    let height = if has_ink {
        (y_max - y_min).max(1) as usize
    } else {
        1
    };
    let mut pixels = vec![0u8; width * height];
    for (left, top, img) in placed {
        let sx = (left - x_min) as usize;
        let sy = (y_max - top) as usize;
        let bw = img.width as usize;
        for (row, src) in img.pixels.chunks_exact(bw).enumerate() {
            let start = (sy + row) * width + sx;
            for (d, s) in pixels[start..start + bw].iter_mut().zip(src) {
                *d = blend(*d, *s);
            }
        }
    }
    (width as u32, height as u32, pixels)
}

#[test]
fn adr0158_i2_render_bitmap_strike_matches_cli_modes() {
    // Test Mono (1-bit), Gray2 (2-bit), Gray4 (4-bit), Gray (8-bit) EBDT strikes.
    let cases: &[(u8, &[u8], &[u8])] = &[
        (1, &[0b1010_0000, 0b0100_0000], &[255, 0, 255, 0, 255, 0]),
        (
            2,
            &[0b00_01_10_11, 0b11_10_01_00],
            &[0, 85, 170, 255, 170, 85],
        ),
        (4, &[0x05, 0xF0, 0xA2, 0x70], &[0, 85, 255, 170, 34, 119]),
        (8, &[10, 20, 30, 40, 50, 60], &[10, 20, 30, 40, 50, 60]),
    ];
    for &(depth, raw, expected_cov) in cases {
        let image = Buf::new().bytes(&[2, 3, 1, 2, 4]).bytes(raw).done();
        let data = Buf::new().u16(2).u16(0).bytes(&image).done();
        let loc = cblc(
            2,
            &[SizeSpec {
                ppem_x: 12,
                ppem_y: 12,
                bit_depth: depth,
                start_glyph: 1,
                end_glyph: 1,
                subtables: vec![(1, 1, index_offsets(1, 1, 4, &[0, image.len() as u32]))],
                ..SizeSpec::default()
            }],
        );
        let bytes = glyph_font_with(
            &[Vec::new(), rect_glyph(0, 0, 1000, 1000)],
            true,
            false,
            vec![(b"EBDT", data), (b"EBLC", loc)],
        );
        let font = Font::new(&bytes, 0).unwrap();
        assert_eq!(
            render_bitmap_strike(&font, GlyphId(1), 12),
            Some(RenderedImage::Gray(FaceImage {
                left: 1,
                top: 2,
                width: 3,
                rows: 2,
                pixels: expected_cov.to_vec(),
            })),
            "depth {depth}"
        );
        // Mismatched ppem and missing glyph return None.
        assert_eq!(render_bitmap_strike(&font, GlyphId(1), 13), None);
        assert_eq!(render_bitmap_strike(&font, GlyphId(0), 12), None);
    }

    // Test 32-bit BGRA CBDT PNG strike: matching ppem returns unpremultiplied RGBA,
    // mismatched ppem returns None in render_bitmap_strike but scales in render_glyph_color.
    let png = encode_rgba_png(
        2,
        2,
        &[
            255, 0, 0, 128, 0, 255, 0, 255, // row 0
            0, 0, 255, 255, 0, 0, 0, 0, // row 1
        ],
    );
    let cbdt_img = Buf::new()
        .bytes(&[2, 2, 1, 2, 4])
        .u32(png.len() as u32)
        .bytes(&png)
        .done();
    let cbdt = Buf::new().u16(3).u16(0).bytes(&cbdt_img).done();
    let cblc_t = cblc(
        3,
        &[SizeSpec {
            ppem_x: 12,
            ppem_y: 12,
            bit_depth: 32,
            start_glyph: 1,
            end_glyph: 1,
            subtables: vec![(1, 1, index_offsets(1, 17, 4, &[0, cbdt_img.len() as u32]))],
            ..SizeSpec::default()
        }],
    );
    let bytes = glyph_font_with(
        &[Vec::new(), Vec::new()],
        true,
        false,
        vec![(b"CBDT", cbdt), (b"CBLC", cblc_t)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(
        render_bitmap_strike(&font, GlyphId(1), 12),
        Some(RenderedImage::Rgba(RgbaImage {
            left: 1,
            top: 2,
            width: 2,
            rows: 2,
            pixels: vec![
                255, 0, 0, 128, 0, 255, 0, 255, //
                0, 0, 255, 255, 0, 0, 0, 0,
            ],
        }))
    );
    assert_eq!(render_bitmap_strike(&font, GlyphId(1), 24), None);

    let outlines = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let opts = PaintOptions {
        ppem: 24,
        ..PaintOptions::default()
    };
    let scaled = render_glyph_color(
        &outlines,
        GlyphId(1),
        24,
        &opts,
        true,
        &mut scratch,
        &mut raster,
    )
    .unwrap();
    match scaled {
        RenderedImage::Rgba(img) => {
            // 12 ppem -> 24 ppem on 1000 upem: unscaled x_bearing=83, width=167 -> floor(1.992)..ceil(6.0) = 1..6.
            assert_eq!((img.width, img.rows), (5, 5));
        }
        other => panic!("expected scaled Rgba, got {other:?}"),
    }
}

#[test]
fn adr0158_i3_compose_gray_glyphs_matches_legacy_text_image() {
    // Glyph 1: ' ' (empty, advance 400)
    // Glyph 2: 'f' (0..300 x 0..700, advance 400)
    // Glyph 3: 'i' (0..200 x 0..700, advance 300)
    // Glyph 4: 'fi' ligature (0..500 x 0..700, advance 600)
    // Glyph 5: 'A' (0..400 x 0..700, advance 500)
    // Glyph 6: 'V' (0..400 x 0..700, advance 500)
    // Glyph 7: 'X' negative bearing (-150..150 x 0..500, advance 300, lsb = -150)
    let glyphs = vec![
        Vec::new(),
        Vec::new(),
        rect_glyph(0, 0, 300, 700),
        rect_glyph(0, 0, 200, 700),
        rect_glyph(0, 0, 500, 700),
        rect_glyph(0, 0, 400, 700),
        rect_glyph(0, 0, 400, 700),
        rect_glyph(-150, 0, 150, 500),
    ];
    let (glyf, loca) = glyf_loca(&glyphs, false);
    let gsub = simple_layout(
        &[b"liga"],
        vec![lookup(4, 0, vec![ligature_subst(2, &[(&[3], 4)])])],
    );
    let gpos = simple_layout(&[b"kern"], vec![lookup(2, 0, vec![pair_pos(5, 6, -100)])]);
    let hmtx_pairs = vec![
        (500, 0),
        (400, 0),
        (400, 0),
        (300, 0),
        (600, 0),
        (500, 0),
        (500, 0),
        (300, -150),
    ];
    let mut tables = vec![
        (
            b"cmap",
            cmap(&[(
                3,
                10,
                cmap12_13(
                    12,
                    &[
                        (0x20, 0x20, 1),
                        (0x41, 0x41, 5),
                        (0x56, 0x56, 6),
                        (0x58, 0x58, 7),
                        (0x66, 0x66, 2),
                        (0x69, 0x69, 3),
                    ],
                ),
            )]),
        ),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(hmtx_pairs.len() as u16)),
        (b"hmtx", hmtx(&hmtx_pairs, &[])),
        (b"maxp", maxp05(glyphs.len() as u16)),
        (b"GPOS", gpos),
        (b"GSUB", gsub),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    tables.sort_by_key(|t| *t.0);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());

    for text in ["", " ", "fi", "AV", "X", " A X "] {
        let ppem = 10u16;
        let mut input = UnicodeBuffer::new();
        input.push_utf8(text.as_bytes(), 0, None);
        input.number_clusters();
        let props = SegmentProperties::default().guess(&input, None);
        let plan = ShapePlan::new(font.default_instance(), props, &[]);
        let s = i32::from(ppem) * 64;
        let scale = Scale::new(
            HbScale::for_font(&font, s, s),
            u32::from(ppem),
            u32::from(ppem),
        );
        let shaped =
            sofel_shape::shape_with_extents(font.default_instance(), &scale, &plan, input, &|g| {
                font.default_instance()
                    .glyf_extents(g)
                    .or_else(|| outlines.glyph_extents(g))
            });

        let mut scratch = Scratch::default();
        let mut raster = Rasterizer::new();
        let (exp_w, exp_h, exp_pixels) = legacy_compose_gray(&shaped, |g| {
            FaceImage::from(
                sofel_glyph_render::render(&outlines, g, ppem, &mut scratch, &mut raster).unwrap(),
            )
        });

        let via_compose = compose_gray_glyphs(&shaped, |g| {
            Ok(FaceImage::from(
                sofel_glyph_render::render(&outlines, g, ppem, &mut scratch, &mut raster).unwrap(),
            ))
        })
        .unwrap();
        assert_eq!(
            (via_compose.width, via_compose.rows),
            (exp_w, exp_h),
            "{text:?}"
        );
        assert_eq!(via_compose.pixels, exp_pixels, "{text:?}");

        let via_sfnt = render_text_gray_sfnt(&outlines, ppem, text, &[], None).unwrap();
        assert_eq!(via_sfnt, via_compose, "{text:?}");

        let via_face =
            render_text_gray_face(Face::Sfnt(&font), ppem, None, text, &[], None).unwrap();
        assert_eq!(via_face, via_compose, "{text:?}");
    }
}

#[test]
fn adr0158_i4_render_text_color_composites_colr_and_emoji_sequences() {
    // 1. COLRv0 + COLRv1 + OT-SVG + monochrome outline fallback + space + overlapping glyphs.
    // 1000 upem, 10 ppem => 100 units = 1 px.
    let glyphs = vec![
        Vec::new(),                   // 0: .notdef
        Vec::new(),                   // 1: ' ' (space, advance 200 = 2px)
        rect_glyph(0, 0, 400, 400),   // 2: 'M' monochrome outline (4x4px), advance 400
        rect_glyph(0, 0, 400, 400),   // 3: layer A (0..4 x 0..4)
        rect_glyph(200, 0, 600, 400), // 4: layer B (2..6 x 0..4)
        Vec::new(), // 5: 'C' COLRv0 (layers 3 red opaque, 4 semi-blue overlapping), advance 300 -> overlaps next glyph!
        Vec::new(), // 6: 'V' COLRv1 (PaintGlyph(3) solid green), advance 400
        Vec::new(), // 7: 'S' OT-SVG (rect context-fill 0..400 x 0..400), advance 400
    ];
    let (glyf, loca) = glyf_loca(&glyphs, false);
    // COLR v1: p0 = PaintGlyph(3) -> PaintSolid(palette 1 = green, alpha 1.0)
    let mut p0 = Buf::new().u8(10).u24(0).u16(3).done();
    let solid_green = Buf::new().u8(2).u16(1).i16(0x4000).done();
    let off = p0.len() as u32;
    p0[1..4].copy_from_slice(&off.to_be_bytes()[1..]);
    p0.extend_from_slice(&solid_green);
    let colr = colr_v1(&[(5, 0, 2)], &[(3, 0), (4, 2)], &[p0], &[(6, 0)], &[], &[]);
    // CPAL BGRA: 0 = red [0, 0, 255, 255], 1 = green [0, 255, 0, 255], 2 = half blue [255, 0, 0, 128]
    let cpal_t = cpal(
        3,
        &[0],
        &[[0, 0, 255, 255], [0, 255, 0, 255], [255, 0, 0, 128]],
        None,
    );
    let svg_doc = br##"<svg viewBox="0 0 1000 1000"><g id="glyph7"><rect x="0" y="-400" width="400" height="400" fill="context-fill"/></g></svg>"##.to_vec();
    let svg_t = svg_table(&[(7, 7, svg_doc)]);
    let hmtx_pairs = vec![
        (500, 0),
        (200, 0),
        (400, 0),
        (400, 0),
        (400, 200),
        (300, 0),
        (400, 0),
        (400, 0),
    ];
    let mut tables = vec![
        (
            b"cmap",
            cmap(&[(
                3,
                10,
                cmap12_13(
                    12,
                    &[
                        (0x20, 0x20, 1),
                        (0x43, 0x43, 5),
                        (0x4D, 0x4D, 2),
                        (0x53, 0x53, 7),
                        (0x56, 0x56, 6),
                    ],
                ),
            )]),
        ),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(hmtx_pairs.len() as u16)),
        (b"hmtx", hmtx(&hmtx_pairs, &[])),
        (b"maxp", maxp05(glyphs.len() as u16)),
        (b"COLR", colr),
        (b"CPAL", cpal_t),
        (b"SVG ", svg_t),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    tables.sort_by_key(|t| *t.0);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let fg = Color::new(10, 20, 30, 255);
    let opts = PaintOptions {
        palette: Palette::Font(0),
        foreground: fg,
        ppem: 10,
    };

    // Empty and spaces-only return transparent RGBA without error.
    assert_eq!(
        render_text_color(&outlines, 10, &opts, true, "", &[], None).unwrap(),
        RgbaImage {
            left: 0,
            top: 0,
            width: 1,
            rows: 1,
            pixels: vec![0, 0, 0, 0],
        }
    );
    assert_eq!(
        render_text_color(&outlines, 10, &opts, true, " ", &[], None).unwrap(),
        RgbaImage {
            left: 0,
            top: 0,
            width: 2,
            rows: 1,
            pixels: vec![0; 8],
        }
    );

    // Overlapping COLRv0 ('C', width 6px, advance 3px) + monochrome 'M' (4px at x=3..7) -> width 7px, height 4px.
    // x=0..2: red [255,0,0,255]; x=2..3: red+half_blue; x=3..7: fg [10,20,30,255] SrcOver previous!
    let mixed = render_text_color(&outlines, 10, &opts, true, "CM", &[], None).unwrap();
    assert_eq!((mixed.width, mixed.rows), (7, 4));
    assert_eq!(&mixed.pixels[0..4], &[255, 0, 0, 255]); // x=0: red
    assert_eq!(&mixed.pixels[3 * 4..4 * 4], &[10, 20, 30, 255]); // x=3: opaque monochrome M over C
    assert_eq!(&mixed.pixels[6 * 4..7 * 4], &[10, 20, 30, 255]); // x=6: M right edge

    // Mixed COLRv1 ('V') + space (' ') + OT-SVG ('S') + monochrome ('M')
    // Advances: V=4, ' '=2, S=4, M=4 -> total width 14, height 4.
    let all_types = render_text_color(&outlines, 10, &opts, true, "V SM", &[], None).unwrap();
    assert_eq!((all_types.width, all_types.rows), (14, 4));
    assert_eq!(&all_types.pixels[0..4], &[0, 255, 0, 255]); // V: green
    assert_eq!(&all_types.pixels[4 * 4..5 * 4], &[0, 0, 0, 0]); // space: transparent
    assert_eq!(&all_types.pixels[6 * 4..7 * 4], &[10, 20, 30, 255]); // S: OT-SVG context-fill = fg
    assert_eq!(&all_types.pixels[10 * 4..11 * 4], &[10, 20, 30, 255]); // M: monochrome = fg

    // 2. Bitmap-only CBDT (no glyf/loca) with emoji sequences (skin tone, ZWJ, flag, keycap) + space.
    let green_png = encode_rgba_png(2, 2, &[[0, 255, 0, 255]; 4].concat());
    let blue_png = encode_rgba_png(2, 2, &[[0, 0, 255, 255]; 4].concat());
    let yellow_png = encode_rgba_png(2, 2, &[[255, 255, 0, 255]; 4].concat());
    let cyan_png = encode_rgba_png(2, 2, &[[0, 255, 255, 255]; 4].concat());
    let make_cbdt_rec = |png: &[u8]| {
        Buf::new()
            .bytes(&[2, 2, 0, 2, 3])
            .u32(png.len() as u32)
            .bytes(png)
            .done()
    };
    let recs = [
        make_cbdt_rec(&green_png),
        make_cbdt_rec(&blue_png),
        make_cbdt_rec(&yellow_png),
        make_cbdt_rec(&cyan_png),
    ];
    let mut cbdt_buf = Buf::new().u16(3).u16(0);
    let mut offsets = vec![0u32];
    let mut off = 0u32;
    for r in &recs {
        cbdt_buf = cbdt_buf.bytes(r);
        off += r.len() as u32;
        offsets.push(off);
    }
    let cblc_emoji = cblc(
        3,
        &[SizeSpec {
            ppem_x: 10,
            ppem_y: 10,
            bit_depth: 32,
            start_glyph: 10,
            end_glyph: 13,
            subtables: vec![(10, 13, index_offsets(1, 17, 4, &offsets))],
            ..SizeSpec::default()
        }],
    );
    // Gids: 0=.notdef, 1=' ', 2..9 components, 10=👍🏽, 11=👨‍👩‍👧‍👦, 12=🇯🇵, 13=1️⃣
    let gsub_emoji = simple_layout(
        &[b"liga"],
        vec![lookup(
            4,
            0,
            vec![
                ligature_subst(2, &[(&[3], 10)]),                // 👍🏽
                ligature_subst(4, &[(&[5, 6, 5, 7, 5, 8], 11)]), // 👨‍👩‍👧‍👦 (reuse 5=ZWJ,6=👩,7=👧,8=👦)
                ligature_subst(9, &[(&[14], 12)]),               // 🇯🇵
                ligature_subst(15, &[(&[16, 17], 13)]),          // 1️⃣
            ],
        )],
    );
    let emoji_map: [(u32, u32); 13] = [
        (0x20, 1),
        (0x1F44D, 2),
        (0x1F3FD, 3),
        (0x1F468, 4),
        (0x200D, 5),
        (0x1F469, 6),
        (0x1F467, 7),
        (0x1F466, 8),
        (0x1F1EF, 9),
        (0x1F1F5, 14),
        (0x0031, 15),
        (0xFE0F, 16),
        (0x20E3, 17),
    ];
    let mut emoji_adv = vec![(300u16, 0i16); 18];
    emoji_adv[1] = (200, 0); // space 2px at 10ppem
    let mut emoji_cmap_groups: Vec<(u32, u32, u32)> =
        emoji_map.iter().map(|&(c, g)| (c, c, g)).collect();
    emoji_cmap_groups.sort();
    let mut emoji_tables = vec![
        (b"cmap", cmap(&[(3, 10, cmap12_13(12, &emoji_cmap_groups))])),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(18)),
        (b"hmtx", hmtx(&emoji_adv, &[])),
        (b"maxp", maxp05(18)),
        (b"GSUB", gsub_emoji),
        (b"CBLC", cblc_emoji),
        (b"CBDT", cbdt_buf.done()),
    ];
    emoji_tables.sort_by_key(|t| *t.0);
    let emoji_bytes = sfnt(&emoji_tables);
    let emoji_font = Font::new(&emoji_bytes, 0).unwrap();
    let emoji_outlines = Outlines::new(emoji_font.default_instance());
    let emoji_opts = PaintOptions {
        palette: Palette::Font(0),
        foreground: Color::new(0, 0, 0, 255),
        ppem: 10,
    };
    let seq = "\u{1F44D}\u{1F3FD} \u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}\u{1F1EF}\u{1F1F5}\u{0031}\u{FE0F}\u{20E3}";
    let rendered_seq =
        render_text_color(&emoji_outlines, 10, &emoji_opts, true, seq, &[], None).unwrap();
    // Advances: 10 (3px), space (2px), 11 (3px), 12 (3px), 13 (3px) -> width 14px, height 2px.
    assert_eq!((rendered_seq.width, rendered_seq.rows), (14, 2));
    assert_eq!(&rendered_seq.pixels[0..4], &[0, 255, 0, 255]); // 👍🏽
    assert_eq!(&rendered_seq.pixels[3 * 4..4 * 4], &[0, 0, 0, 0]); // space
    assert_eq!(&rendered_seq.pixels[5 * 4..6 * 4], &[0, 0, 255, 255]); // 👨‍👩‍👧‍👦
    assert_eq!(&rendered_seq.pixels[8 * 4..9 * 4], &[255, 255, 0, 255]); // 🇯🇵
    assert_eq!(&rendered_seq.pixels[11 * 4..12 * 4], &[0, 255, 255, 255]); // 1️⃣

    // 3. sbix font (no glyf/loca) with space + PNG glyph.
    let sbix_png = encode_rgba_png(2, 2, &[[255, 0, 128, 255]; 4].concat());
    let sbix_t = sbix(
        1,
        &[(10, 72, vec![None, None, Some((0, 0, *b"png ", sbix_png))])],
    );
    let mut sbix_tables = vec![
        (
            b"cmap",
            cmap(&[(
                3,
                10,
                cmap12_13(12, &[(0x20, 0x20, 1), (0x1F600, 0x1F600, 2)]),
            )]),
        ),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(3)),
        (b"hmtx", hmtx(&[(500, 0), (200, 0), (300, 0)], &[])),
        (b"maxp", maxp05(3)),
        (b"sbix", sbix_t),
    ];
    sbix_tables.sort_by_key(|t| *t.0);
    let sbix_bytes = sfnt(&sbix_tables);
    let sbix_font = Font::new(&sbix_bytes, 0).unwrap();
    let sbix_outlines = Outlines::new(sbix_font.default_instance());
    let sbix_img =
        render_text_color(&sbix_outlines, 10, &emoji_opts, true, " 😀", &[], None).unwrap();
    assert_eq!((sbix_img.width, sbix_img.rows), (5, 2));
    assert_eq!(&sbix_img.pixels[0..4], &[0, 0, 0, 0]); // space
    assert_eq!(&sbix_img.pixels[2 * 4..3 * 4], &[255, 0, 128, 255]); // 😀
}

#[test]
fn adr0158_a2_render_text_color_composites_colr_and_png() {
    let png = encode_rgba_png(2, 2, &[[0, 128, 255, 255]; 4].concat());
    let cbdt_img = Buf::new()
        .bytes(&[2, 2, 0, 2, 3])
        .u32(png.len() as u32)
        .bytes(&png)
        .done();
    let cbdt = Buf::new().u16(3).u16(0).bytes(&cbdt_img).done();
    let cblc_t = cblc(
        3,
        &[SizeSpec {
            ppem_x: 10,
            ppem_y: 10,
            bit_depth: 32,
            start_glyph: 3,
            end_glyph: 3,
            subtables: vec![(3, 3, index_offsets(1, 17, 4, &[0, cbdt_img.len() as u32]))],
            ..SizeSpec::default()
        }],
    );
    let glyphs = vec![
        Vec::new(),
        rect_glyph(0, 0, 200, 200),
        Vec::new(),
        Vec::new(),
    ];
    let (glyf, loca) = glyf_loca(&glyphs, false);
    let colr = colr_v0(&[(2, 0, 1)], &[(1, 0)]);
    let cpal_t = cpal(1, &[0], &[[0, 0, 255, 255]], None);
    let mut tables = vec![
        (
            b"cmap",
            cmap(&[(
                3,
                10,
                cmap12_13(12, &[(0x41, 0x41, 2), (0x1F600, 0x1F600, 3)]),
            )]),
        ),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(4)),
        (
            b"hmtx",
            hmtx(&[(500, 0), (300, 0), (300, 0), (300, 0)], &[]),
        ),
        (b"maxp", maxp05(4)),
        (b"COLR", colr),
        (b"CPAL", cpal_t),
        (b"CBLC", cblc_t),
        (b"CBDT", cbdt),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    tables.sort_by_key(|t| *t.0);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let opts = PaintOptions {
        palette: Palette::Font(0),
        foreground: Color::new(0, 0, 0, 255),
        ppem: 10,
    };
    let img = render_text_color(&outlines, 10, &opts, true, "A😀", &[], None).unwrap();
    assert_eq!((img.width, img.rows), (6, 2));
    assert_eq!(&img.pixels[0..4], &[255, 0, 0, 255]); // COLR A
    assert_eq!(&img.pixels[3 * 4..4 * 4], &[0, 128, 255, 255]); // CBDT PNG 😀

    // compose_color_glyphs handles empty glyphs directly.
    let empty_buf = UnicodeBuffer::new();
    let plan = ShapePlan::new(
        font.default_instance(),
        SegmentProperties::default().guess(&empty_buf, None),
        &[],
    );
    let shaped = sofel_shape::shape(
        font.default_instance(),
        &Scale::unscaled(&font),
        &plan,
        empty_buf,
    );
    let out = compose_color_glyphs(&shaped, Color::new(0, 0, 0, 255), |_| unreachable!()).unwrap();
    assert_eq!((out.width, out.rows, out.pixels), (1, 1, vec![0, 0, 0, 0]));
}

#[test]
fn adr0244_i4_i5_render_text_with_reuses_plan_and_bgra_pixels() {
    // 1000 upem, 20 ppem => 100 units = 2 px.
    // Build a font with:
    // - glyph 1 (' '): empty space
    // - glyph 2 ('B'): huge COLRv1 glyph (0..1200 x 0..1200 => 24x24 px) with semi-transparent color
    // - glyph 3 ('S'): tiny COLRv1 glyph (0..200 x 0..200 => 4x4 px) with different color
    // - glyph 4 ('M'): monochrome outline (100..300 x 100..300 => 4x4 px)
    // - glyph 5 (layer for B): rect 0..1200 x 0..1200
    // - glyph 6 (layer for S): rect 0..200 x 0..200
    let glyphs = vec![
        Vec::new(),                     // 0: .notdef
        Vec::new(),                     // 1: ' '
        Vec::new(),                     // 2: 'B' COLRv1 large
        Vec::new(),                     // 3: 'S' COLRv1 small
        rect_glyph(100, 100, 300, 300), // 4: 'M' gray
        rect_glyph(0, 0, 1200, 1200),   // 5: large layer
        rect_glyph(0, 0, 200, 200),     // 6: small layer
    ];
    let (glyf, loca) = glyf_loca(&glyphs, false);

    // Paint 0 (large B): PaintGlyph(5) -> PaintSolid(palette 0 = semi-red, alpha 0.5)
    let mut p_large = Buf::new().u8(10).u24(0).u16(5).done();
    let solid_large = Buf::new().u8(2).u16(0).i16(0x2000).done();
    let off = p_large.len() as u32;
    p_large[1..4].copy_from_slice(&off.to_be_bytes()[1..]);
    p_large.extend_from_slice(&solid_large);

    // Paint 1 (small S): PaintGlyph(6) -> PaintSolid(palette 1 = opaque green, alpha 1.0)
    let mut p_small = Buf::new().u8(10).u24(0).u16(6).done();
    let solid_small = Buf::new().u8(2).u16(1).i16(0x4000).done();
    let off = p_small.len() as u32;
    p_small[1..4].copy_from_slice(&off.to_be_bytes()[1..]);
    p_small.extend_from_slice(&solid_small);

    let colr = colr_v1(&[], &[], &[p_large, p_small], &[(2, 0), (3, 1)], &[], &[]);
    let cpal_t = cpal(2, &[0], &[[0, 0, 255, 255], [0, 255, 0, 255]], None);
    let hmtx_pairs = vec![
        (500, 0),
        (200, 0),
        (1200, 0),
        (300, 0),
        (400, 100),
        (1200, 0),
        (200, 0),
    ];
    let mut tables = vec![
        (
            b"cmap",
            cmap(&[(
                3,
                10,
                cmap12_13(
                    12,
                    &[
                        (0x20, 0x20, 1),
                        (0x42, 0x42, 2),
                        (0x4D, 0x4D, 4),
                        (0x53, 0x53, 3),
                    ],
                ),
            )]),
        ),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(hmtx_pairs.len() as u16)),
        (b"hmtx", hmtx(&hmtx_pairs, &[])),
        (b"maxp", maxp05(glyphs.len() as u16)),
        (b"COLR", colr),
        (b"CPAL", cpal_t),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    tables.sort_by_key(|t| *t.0);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let ppem = 20u16;
    let opts = PaintOptions {
        palette: Palette::Font(0),
        foreground: Color::new(15, 25, 35, 255),
        ppem,
    };

    let mut scratch = Scratch::default();
    let mut color = ColorScratch::default();
    let mut raster = Rasterizer::new();

    // First verify `render_text_gray_sfnt_with` matches `render_text_gray_sfnt` across lines.
    let gray_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_iso15924(b"Latn").unwrap()),
        language: None,
    };
    let plan = ShapePlan::new(font.default_instance(), gray_props, &[]);
    for text in ["M", "M ", " M M", ""] {
        let expected = render_text_gray_sfnt(&outlines, ppem, text, &[], None).unwrap();
        let actual =
            render_text_gray_sfnt_with(&outlines, &plan, ppem, text, &mut scratch, &mut raster)
                .unwrap();
        assert_eq!(actual, expected, "gray text {text:?}");
    }

    // Next verify `render_text_color_with` matches `render_text_color` bit-for-bit across
    // large -> small -> empty -> mixed sequences reusing the same Plan/Scratch/ColorScratch/Rasterizer.
    for text in ["B", "S", "B S", "BM S", " ", ""] {
        let expected = render_text_color(&outlines, ppem, &opts, true, text, &[], None).unwrap();
        let actual = render_text_color_with(
            &outlines,
            &plan,
            ppem,
            &opts,
            true,
            text,
            &mut scratch,
            &mut color,
            &mut raster,
        )
        .unwrap();
        assert_eq!(actual, expected, "color text {text:?}");
    }

    // Verify `render_glyph_color_into` leaves zero stale pixels when reusing a single `RenderedImage`
    // and `ColorScratch` from a large glyph (24x24) -> small glyph (4x4) -> gray fallback -> empty.
    let mut reused = RenderedImage::Rgba(RgbaImage::default());
    for gid in [GlyphId(2), GlyphId(3), GlyphId(4), GlyphId(1), GlyphId(2)] {
        let expected =
            render_glyph_color(&outlines, gid, ppem, &opts, true, &mut scratch, &mut raster)
                .unwrap();
        render_glyph_color_into(
            &outlines,
            gid,
            ppem,
            &opts,
            true,
            &mut scratch,
            &mut color,
            &mut raster,
            &mut reused,
        )
        .unwrap();
        assert_eq!(reused, expected, "glyph {}", gid.0);
    }
}

#[test]
fn adr0250_i4_text_render_autohint_matches_per_glyph() {
    let g_empty: Vec<u8> = Vec::new();
    let g_m = simple_glyph(
        &[&[
            Pt::On(50, 0),
            Pt::On(50, 700),
            Pt::On(200, 700),
            Pt::On(200, 500),
            Pt::On(600, 500),
            Pt::On(600, 0),
        ]],
        false,
        &[],
    );
    let g_i = simple_glyph(
        &[&[
            Pt::On(100, 0),
            Pt::On(100, 520),
            Pt::On(220, 520),
            Pt::On(220, 0),
        ]],
        false,
        &[],
    );
    let (glyf, loca) = glyf_loca(&[g_empty.clone(), g_empty, g_m, g_i], false);
    let cmap_sub = cmap12_13(12, &[(0x20, 0x20, 1), (0x49, 0x49, 3), (0x4D, 0x4D, 2)]);
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"cmap", cmap(&[(3, 10, cmap_sub)])),
        (b"glyf", glyf),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(4)),
        (
            b"hmtx",
            hmtx(&[(500, 0), (250, 0), (700, 50), (320, 100)], &[]),
        ),
        (b"loca", loca),
        (b"maxp", maxp05(4)),
    ];
    tables.sort_by_key(|(tag, _)| **tag);
    let font_bytes = sfnt(&tables);

    let per_glyph_reference = |outlines: &Outlines<'_, '_, '_>,
                               ppem: u16,
                               text: &str,
                               props: Option<SegmentProperties>,
                               hint_props: &HintProperties| {
        let mut input = UnicodeBuffer::new();
        input.push_utf8(text.as_bytes(), 0, None);
        input.number_clusters();
        let resolved = props.unwrap_or_default().guess(&input, None);
        let plan = ShapePlan::new(outlines.instance(), resolved, &[]);
        let scale_val = i32::from(ppem) * 64;
        let scale = Scale::new(
            HbScale::for_font(outlines.font(), scale_val, scale_val),
            u32::from(ppem),
            u32::from(ppem),
        );
        let glyphs = shape_with_extents(outlines.instance(), &scale, &plan, input, &|g| {
            outlines
                .instance()
                .glyf_extents(g)
                .or_else(|| outlines.glyph_extents(g))
        });
        compose_gray_glyphs(&glyphs, |glyph| {
            // Fresh AutoHintCache + Outlines::load_with_hint_properties per glyph.
            let mut fresh_scratch = Scratch::default();
            let mut fresh_raster = Rasterizer::new();
            let (info, _) = outlines
                .load_with_hint_properties(
                    glyph,
                    ppem,
                    HintMode::Auto,
                    HintTarget::Normal,
                    &mut fresh_scratch,
                    hint_props,
                )
                .map_err(RenderError::Outline)?;
            let bmp = render_loaded(info, ppem, &mut fresh_scratch, &mut fresh_raster)?;
            Ok(FaceImage {
                left: bmp.left,
                top: bmp.top,
                width: bmp.width,
                rows: bmp.rows,
                pixels: bmp.pixels.to_vec(),
            })
        })
        .unwrap()
    };

    let check_font = |bytes: &[u8], ppem: u16, texts: &[&str], hint_props: &HintProperties| {
        let font = Font::new(bytes, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let resolved = ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_iso15924(b"Latn").unwrap()),
            language: None,
        };
        let seg_props = Some(SegmentProperties {
            direction: Some(Direction::Ltr),
            script: resolved.script,
            language: None,
        });
        let plan = ShapePlan::new(font.default_instance(), resolved, &[]);
        let mut cache = AutoHintCache::new_with_properties(&outlines, hint_props).unwrap();
        let mut scratch = Scratch::default();
        let mut raster = Rasterizer::new();

        for &text in texts {
            let expected =
                per_glyph_reference(&outlines, ppem, text, seg_props.clone(), hint_props);
            let actual_text = render_text_gray_sfnt_auto_hinted(
                &outlines,
                ppem,
                text,
                &[],
                seg_props.clone(),
                hint_props,
            )
            .unwrap();
            let expected_guessed = per_glyph_reference(&outlines, ppem, text, None, hint_props);
            let actual_guessed =
                render_text_gray_sfnt_auto_hinted(&outlines, ppem, text, &[], None, hint_props)
                    .unwrap();
            assert_eq!(actual_guessed, expected_guessed, "guessed {text:?}");
            let actual_with = render_text_gray_sfnt_auto_hinted_with(
                &outlines,
                &plan,
                ppem,
                text,
                &mut cache,
                hint_props,
                &mut scratch,
                &mut raster,
            )
            .unwrap();
            assert_eq!(actual_text, expected, "auto_hinted {text:?}");
            assert_eq!(actual_with, expected, "auto_hinted_with {text:?}");
        }
    };

    let default_props = HintProperties::default();
    let custom_props = HintProperties {
        increase_x_height: 24,
        ..HintProperties::default()
    };
    check_font(
        &font_bytes,
        16,
        &["M", "I", "MIIM", " M I M ", ""],
        &default_props,
    );
    check_font(&font_bytes, 16, &["MIIM", " M "], &custom_props);

    let font = Font::new(&font_bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let invalid = HintProperties {
        fallback_script: Some(u32::MAX),
        ..HintProperties::default()
    };
    assert_eq!(
        render_text_gray_sfnt_auto_hinted(&outlines, 16, "", &[], None, &invalid),
        Err(TextImageError::Render(RenderError::Outline(
            OutlineError::InvalidHintProperties
        )))
    );

    let testdata = std::env::var_os("SOFEL_TESTDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata")
        });
    let roboto_path = testdata.join("harfbuzz/perf/fonts/Roboto-Regular.ttf");
    match std::fs::read(&roboto_path) {
        Ok(roboto) => {
            check_font(
                &roboto,
                16,
                &["Hello, Hello! 012345", "ffffi fl", "  ", ""],
                &default_props,
            );
            check_font(&roboto, 14, &["abcdefg ABCDEFG"], &custom_props);
        }
        Err(e) => {
            assert!(
                std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                "missing {}: {e}; run scripts/fetch-testdata.sh",
                roboto_path.display()
            );
        }
    }
}
