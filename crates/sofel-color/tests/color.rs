//! Palettes, painting, recording and glyph boxes on fonts built with the
//! ADR 0007 builders (ADR 0023).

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
#[path = "support/gzip.rs"]
#[allow(dead_code)]
mod gzip;

use build::*;
use sofel_color::{
    ColorFormat, ColorFormats, PaintCommand, PaintOptions, Painted, Palette, RecordedBrush,
    Recording, Scratch, base_paint, clip_box, color_formats, find_palette, glyph_color_format,
    glyph_extents, layer_paint, layer_paint_count, layers, paint, paint_recording,
    palette_color_name_id, palette_colors, palette_count, palette_flags, palette_name_id,
};
use sofel_outline::Outlines;
use sofel_outline::font::Font;
use sofel_outline::font::geom::{
    Brush, Color, CompositeMode, GlyphExtents, Image, Painter, Rect, Solid, Transform,
};

const RED: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [255, 0, 0, 255];
const HALF: [u8; 4] = [10, 20, 30, 128];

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

/// A paint and its child right after it: `parent` has a 24-bit child
/// offset at byte 1 that is set to the parent's length.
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

/// The test font:
/// - glyph 1: a square, 100..500 × 0..400; glyph 2: 0..1000 × 0..1000;
/// - glyph 3: COLRv0 layers (1, palette 0), (2, foreground), (1, palette 5);
/// - glyph 4: PaintGlyph(1) of PaintSolid(1, alpha 0.5);
/// - glyph 5: PaintColrGlyph(5), a cycle;
/// - glyph 6: PaintGlyph(1) of a linear gradient, with a clip box;
/// - glyph 7: a PaintSolid with nothing to clip it;
/// - glyph 8: PaintComposite(screen) of a solid over PaintGlyph(2);
/// - glyph 9: PaintColrLayers of layers 0 (itself) and 1 (glyph 4's paint).
fn font_bytes() -> Vec<u8> {
    let glyphs = vec![
        Vec::new(),
        square(100, 0, 500, 400),
        square(0, 0, 1000, 1000),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ];
    let p0 = with_child(paint_glyph(1), solid(1, 0x2000));
    let p1 = Buf::new().u8(11).u16(5).done();
    let line = Buf::new()
        .u8(1)
        .u16(2)
        .i16(0x4000)
        .u16(0xFFFF)
        .i16(0x4000)
        .i16(0)
        .u16(0)
        .i16(0x4000)
        .done();
    let mut linear = Buf::new()
        .u8(4)
        .u24(16)
        .i16(0)
        .i16(0)
        .i16(100)
        .i16(0)
        .i16(0)
        .i16(100)
        .done();
    linear.extend(line);
    let p2 = with_child(paint_glyph(1), linear);
    let p3 = solid(0, 0x4000);
    let mut p4 = Buf::new().u8(32).u24(8).u8(13).u24(13).done();
    p4.extend(solid(1, 0x4000));
    p4.extend(with_child(paint_glyph(2), solid(0, 0x4000)));
    let p5 = Buf::new().u8(1).u8(2).u32(0).done();
    let colr = colr_v1(
        &[(3, 0, 3)],
        &[(1, 0), (2, 0xFFFF), (1, 5)],
        &[p0, p1, p2, p3, p4, p5],
        &[(4, 0), (5, 1), (6, 2), (7, 3), (8, 4), (9, 5)],
        &[5, 0],
        &[(
            6,
            6,
            Buf::new().u8(1).i16(0).i16(-10).i16(600).i16(500).done(),
        )],
    );
    let cpal = cpal(
        2,
        &[0, 2],
        &[RED, GREEN, BLUE, HALF],
        Some((Some(vec![1, 2]), Some(vec![300, 301]), Some(vec![400, 401]))),
    );
    glyph_font_with(
        &glyphs,
        false,
        false,
        vec![(b"COLR", colr), (b"CPAL", cpal)],
    )
}

fn color(b: [u8; 4]) -> Color {
    Color::new(b[2], b[1], b[0], b[3])
}

fn record<'a>(font: &Font<'a>, glyph: u32, options: &PaintOptions<'a>) -> (Painted, Recording<'a>) {
    let mut rec = Recording::new();
    let p = paint_recording(font, glyph, options, &mut Scratch::default(), &mut rec);
    (p, rec)
}

#[test]
fn palettes() {
    let bytes = font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(palette_count(&font), 2);
    assert_eq!(
        (palette_name_id(&font, 1), palette_name_id(&font, 2)),
        (301, 0xFFFF)
    );
    assert_eq!((palette_flags(&font, 0), palette_flags(&font, 1)), (1, 2));
    assert_eq!(palette_color_name_id(&font, 1), 401);
    assert_eq!(
        palette_colors(&font, 1).collect::<Vec<_>>(),
        [color(BLUE), color(HALF)]
    );
    assert_eq!(find_palette(&font, 1), Some(0));
    assert_eq!(find_palette(&font, 2), Some(1));
    assert_eq!(find_palette(&font, 3), None);
    // Version 0: no flags.
    let v0 = cpal(1, &[0], &[RED], None);
    let bytes = glyph_font_with(&[Vec::new()], false, false, vec![(b"CPAL", v0)]);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(find_palette(&font, 1), None);
    assert_eq!(palette_flags(&font, 0), 0);
}

#[test]
fn colr_v0_layers_and_colors() {
    let bytes = font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(
        layers(&font, 3).collect::<Vec<_>>(),
        [(1, Some(0)), (2, None), (1, Some(5))]
    );
    let fg = Color::new(9, 8, 7, 200);
    let options = PaintOptions {
        palette: Palette::Font(7),
        foreground: fg,
        ppem: 0,
    };
    let (p, rec) = record(&font, 3, &options);
    assert_eq!(p, Painted::ColrV0);
    let fills: Vec<(u32, Solid)> = rec
        .commands()
        .iter()
        .map(|c| match c {
            PaintCommand::FillGlyph(g, s) => (*g, *s),
            other => panic!("{other:?}"),
        })
        .collect();
    // Palette 7 does not exist: palette 0. Index 5 is past it: transparent black.
    assert_eq!(fills[0].1.color, color(RED));
    assert_eq!(fills[0].1.source.index, Some(0));
    assert_eq!(fills[1].1.color, fg);
    assert_eq!(fills[1].1.source.index, None);
    assert_eq!(fills[2].1.color, Color::default());
    // A custom palette.
    let custom = [Color::new(1, 2, 3, 4)];
    let options = PaintOptions {
        palette: Palette::Custom(&custom),
        ..PaintOptions::default()
    };
    let (_, rec) = record(&font, 3, &options);
    assert_eq!(
        rec.commands()[0],
        PaintCommand::FillGlyph(
            1,
            Solid {
                color: custom[0],
                source: fills[0].1.source,
            }
        )
    );
}

#[test]
fn colr_v1_solid_glyph_alpha_and_palette() {
    let bytes = font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    let options = PaintOptions {
        palette: Palette::Font(1),
        ..PaintOptions::default()
    };
    let (p, rec) = record(&font, 4, &options);
    assert_eq!(p, Painted::ColrV1);
    match rec.commands() {
        [PaintCommand::FillGlyph(1, s)] => {
            // HALF's alpha 128 × 0.5 = 64.
            assert_eq!(s.color, Color::new(30, 20, 10, 64));
            assert_eq!(s.source.alpha, 0.5);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn colr_v1_cycles_clips_and_bounds() {
    let bytes = font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    let o = PaintOptions::default();
    // A glyph that paints itself: nothing.
    let (p, rec) = record(&font, 5, &o);
    assert_eq!((p, rec.commands().len()), (Painted::ColrV1, 0));
    // Unbounded: nothing.
    let (p, rec) = record(&font, 7, &o);
    assert_eq!((p, rec.commands().len()), (Painted::ColrV1, 0));
    // The clip box and the gradient.
    let (_, rec) = record(&font, 6, &o);
    let c = rec.commands();
    assert_eq!(
        c[0],
        PaintCommand::PushClipRectangle(Rect {
            x_min: 0.0,
            y_min: -10.0,
            x_max: 600.0,
            y_max: 500.0
        })
    );
    assert_eq!(c[1], PaintCommand::PushClipGlyph(1));
    let PaintCommand::Fill(b @ RecordedBrush::Linear { .. }) = &c[2] else {
        panic!("{:?}", c[2]);
    };
    let Brush::Linear { line, p1, .. } = rec.brush(b) else {
        panic!()
    };
    assert_eq!(p1.x, 100.0);
    assert_eq!(line.stops.len(), 2);
    assert_eq!(line.stops[0].offset, 1.0);
    assert_eq!(line.stops[0].color.source.index, None);
    assert_eq!(&c[3..], [PaintCommand::PopClip, PaintCommand::PopClip]);
    // Layers that reach themselves stop at the cycle.
    let (_, rec) = record(&font, 9, &o);
    assert!(
        rec.commands()
            .iter()
            .any(|c| matches!(c, PaintCommand::FillGlyph(1, _)))
    );
}

#[test]
fn colr_v1_composite() {
    let bytes = font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    let (_, rec) = record(&font, 8, &PaintOptions::default());
    let kinds: Vec<&str> = rec
        .commands()
        .iter()
        .map(|c| match c {
            PaintCommand::PushGroup(CompositeMode::SrcOver) => "group",
            PaintCommand::PushGroup(CompositeMode::Screen) => "screen",
            PaintCommand::PopGroup(_) => "pop",
            PaintCommand::FillGlyph(2, _) => "fill 2",
            PaintCommand::Fill(_) => "fill",
            _ => "?",
        })
        .collect();
    assert_eq!(kinds, ["group", "fill 2", "screen", "fill", "pop", "pop"]);
}

/// Logs commands; `color_glyph` answers `answer`.
struct Log(Vec<String>, bool);

impl Painter for Log {
    fn push_transform(&mut self, t: Transform) {
        self.0.push(format!("T {t:?}"));
    }
    fn pop_transform(&mut self) {
        self.0.push("/T".into());
    }
    fn push_clip_glyph(&mut self, g: u32) {
        self.0.push(format!("clip {g}"));
    }
    fn push_clip_rectangle(&mut self, r: Rect) {
        self.0.push(format!("rect {r:?}"));
    }
    fn pop_clip(&mut self) {
        self.0.push("/clip".into());
    }
    fn fill(&mut self, b: &Brush<'_>) {
        self.0.push(format!("fill {b:?}"));
    }
    fn fill_glyph(&mut self, g: u32, c: &Solid) {
        self.0.push(format!("fill_glyph {g} {c:?}"));
    }
    fn image(&mut self, i: &Image<'_>) -> bool {
        self.0
            .push(format!("image {:?} {}", i.format, i.data.len()));
        true
    }
    fn push_group(&mut self, m: CompositeMode) {
        self.0.push(format!("group {m:?}"));
    }
    fn pop_group(&mut self, m: CompositeMode) {
        self.0.push(format!("/group {m:?}"));
    }
    fn color_glyph(&mut self, g: u32) -> bool {
        self.0.push(format!("color_glyph {g}"));
        self.1
    }
}

#[test]
fn recording_replays_the_same_commands() {
    let bytes = font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    for g in 0..10 {
        let mut direct = Log(Vec::new(), false);
        let p = paint(
            &font,
            g,
            &PaintOptions::default(),
            &mut Scratch::default(),
            &mut direct,
        );
        let (q, rec) = record(&font, g, &PaintOptions::default());
        assert_eq!(p, q);
        let mut replayed = Log(Vec::new(), false);
        rec.replay(&mut replayed);
        assert_eq!(direct.0, replayed.0, "glyph {g}");
    }
}

#[test]
fn color_glyph_true_stops_the_walk() {
    // PaintColrGlyph(5) of glyph 5 is a cycle at once; build a glyph 10
    // whose paint is PaintColrGlyph(4).
    let bytes = font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    let mut log = Log(Vec::new(), true);
    paint(
        &font,
        5,
        &PaintOptions::default(),
        &mut Scratch::default(),
        &mut log,
    );
    assert!(log.0.is_empty());
}

#[test]
fn formats_and_raw_values() {
    let bytes = font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    let f = color_formats(&font);
    assert!(f.has(ColorFormats::COLR_V0 | ColorFormats::COLR_V1 | ColorFormats::CPAL));
    assert!(!f.has(ColorFormats::SVG));
    assert_eq!(glyph_color_format(&font, 3), Some(ColorFormat::ColrV0));
    assert_eq!(glyph_color_format(&font, 4), Some(ColorFormat::ColrV1));
    assert_eq!(glyph_color_format(&font, 1), None);
    let p = base_paint(&font, 4).unwrap();
    assert_eq!(p.format(), Some(10));
    let sofel_color::Paint::Glyph {
        paint: Some(child),
        glyph: 1,
    } = p.paint().unwrap()
    else {
        panic!()
    };
    assert_eq!(p.at(child).format(), Some(2));
    assert_eq!(clip_box(&font, 6).unwrap().y_min, -10);
    assert_eq!(layer_paint_count(&font), 2);
    assert_eq!(layer_paint(&font, 1).unwrap().offset(), p.offset());
}

#[test]
fn glyph_boxes() {
    let bytes = font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut s = Scratch::default();
    // COLRv0: the union of the layers.
    assert_eq!(
        glyph_extents(&outlines, 3, &mut s),
        Some(GlyphExtents {
            x_bearing: 0,
            y_bearing: 1000,
            width: 1000,
            height: -1000
        })
    );
    // COLRv1 with a clip box: the box.
    assert_eq!(
        glyph_extents(&outlines, 6, &mut s),
        Some(GlyphExtents {
            x_bearing: 0,
            y_bearing: 500,
            width: 600,
            height: -510
        })
    );
    // COLRv1 without: the painted box.
    assert_eq!(
        glyph_extents(&outlines, 4, &mut s),
        Some(GlyphExtents {
            x_bearing: 100,
            y_bearing: 400,
            width: 400,
            height: -400
        })
    );
    // Unbounded and cyclic glyphs: an empty box.
    assert_eq!(
        glyph_extents(&outlines, 7, &mut s),
        Some(GlyphExtents::default())
    );
    assert_eq!(
        glyph_extents(&outlines, 5, &mut s),
        Some(GlyphExtents::default())
    );
    // Not a color glyph: the outline's box.
    assert_eq!(glyph_extents(&outlines, 1, &mut s).unwrap().width, 400);
}

#[test]
fn bitmaps_and_svg() {
    let png = png_header(20, 30);
    let mut data = Buf::new().u16(3).u16(0);
    let image = Buf::new()
        .bytes(&[30, 20, 2, 25, 22])
        .u32(png.len() as u32)
        .bytes(&png)
        .done();
    data = data.bytes(&image);
    let loc = cblc(
        3,
        &[SizeSpec {
            ppem_x: 109,
            ppem_y: 109,
            bit_depth: 32,
            start_glyph: 1,
            end_glyph: 1,
            subtables: vec![(1, 1, index_offsets(1, 17, 4, &[0, image.len() as u32]))],
            ..SizeSpec::default()
        }],
    );
    let svg = svg_table(&[(2, 2, b"<svg/>".to_vec())]);
    let bytes = glyph_font_with(
        &[Vec::new(), Vec::new(), Vec::new()],
        false,
        false,
        vec![(b"CBDT", data.done()), (b"CBLC", loc), (b"SVG ", svg)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let mut log = Log(Vec::new(), false);
    assert_eq!(
        paint(
            &font,
            1,
            &PaintOptions::default(),
            &mut Scratch::default(),
            &mut log
        ),
        Painted::Cbdt
    );
    assert_eq!(log.0, ["image Png 29"]);
    let (_, rec) = record(&font, 1, &PaintOptions::default());
    let PaintCommand::Image(i) = &rec.commands()[0] else {
        panic!()
    };
    assert_eq!((i.width, i.height), (20, 30));
    assert_eq!(i.slant.to_bits(), 0.0f32.to_bits());
    let mut slanted = Recording::new();
    assert_eq!(
        sofel_color::paint_recording_at_with_slant(
            font.default_instance(),
            1,
            &PaintOptions::default(),
            0.3,
            &mut Scratch::default(),
            &mut slanted,
        ),
        Painted::Cbdt
    );
    assert!(
        matches!(slanted.commands(), [PaintCommand::PushTransform(t), PaintCommand::Image(image), PaintCommand::PopTransform]
        if t.xy.to_bits() == 0.3f32.to_bits() && image.slant.to_bits() == 0.0f32.to_bits())
    );
    // 1000 / 109 per pixel.
    assert_eq!(
        i.extents,
        Some(GlyphExtents {
            x_bearing: 18,
            y_bearing: 229,
            width: 183,
            height: -275
        })
    );
    let mut log = Log(Vec::new(), false);
    assert_eq!(
        paint(
            &font,
            2,
            &PaintOptions::default(),
            &mut Scratch::default(),
            &mut log
        ),
        Painted::Svg
    );
    assert_eq!(log.0, ["image Svg { gzip: false } 6"]);
    assert_eq!(sofel_color::svg_document(&font, 2).unwrap().data, b"<svg/>");
    assert_eq!(glyph_color_format(&font, 1), Some(ColorFormat::Cbdt));
    assert_eq!(glyph_color_format(&font, 2), Some(ColorFormat::Svg));
    assert!(color_formats(&font).has(ColorFormats::CBDT | ColorFormats::SVG));
}

#[test]
fn nesting_stops_at_64() {
    // Glyphs 2..=41: a PaintTranslate of PaintColrGlyph(next); glyph 41
    // paints PaintGlyph(1) of a solid. Each glyph is two levels deep, so
    // the walk stops after 32 translations (HarfBuzz's 64 levels), while
    // each paint alone is shallow.
    let mut paints = Vec::new();
    let mut base = Vec::new();
    for g in 2u16..41 {
        let mut p = Buf::new().u8(14).u24(8).i16(1).i16(0).done();
        p.extend(Buf::new().u8(11).u16(g + 1).done());
        base.push((g, paints.len()));
        paints.push(p);
    }
    base.push((41, paints.len()));
    paints.push(with_child(paint_glyph(1), solid(0, 0x4000)));
    let colr = colr_v1(&[], &[], &paints, &base, &[], &[]);
    let cpal = cpal(1, &[0], &[RED], None);
    let mut glyphs = vec![Vec::new(); 42];
    glyphs[1] = square(0, 0, 10, 10);
    let bytes = glyph_font_with(
        &glyphs,
        false,
        false,
        vec![(b"COLR", colr), (b"CPAL", cpal)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let (p, rec) = record(&font, 2, &PaintOptions::default());
    assert_eq!(p, Painted::ColrV1);
    let pushes = rec
        .commands()
        .iter()
        .filter(|c| matches!(c, PaintCommand::PushTransform(_)))
        .count();
    assert_eq!(pushes, 32);
    assert!(
        !rec.commands()
            .iter()
            .any(|c| matches!(c, PaintCommand::FillGlyph(..)))
    );
    // From glyph 30, 12 levels deep: the solid is reached.
    let (_, rec) = record(&font, 30, &PaintOptions::default());
    assert!(
        rec.commands()
            .iter()
            .any(|c| matches!(c, PaintCommand::FillGlyph(1, _)))
    );
}

#[test]
fn adr0066_i3_svg_pixels_gzip_replays_the_expanded_document() {
    let xml = b"<svg><path id='glyph1'/></svg>";
    let member = vec![
        31, 139, 8, 0, 0, 0, 0, 0, 0, 255, 179, 41, 46, 75, 183, 179, 41, 72, 44, 201, 80, 200, 76,
        177, 85, 79, 207, 169, 44, 200, 48, 84, 215, 183, 179, 209, 7, 73, 0, 0, 118, 177, 46, 173,
        30, 0, 0, 0,
    ];
    let mut corrupt = member.clone();
    let crc_offset = corrupt.len() - 8;
    corrupt[crc_offset] ^= 1;
    let bytes = glyph_font_with(
        &[Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        false,
        false,
        vec![(
            b"SVG ",
            svg_table(&[(1, 1, member), (2, 2, xml.to_vec()), (3, 3, corrupt)]),
        )],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let (format, rec) = record(&font, 1, &PaintOptions::default());
    assert_eq!(format, Painted::Svg);
    assert!(matches!(rec.commands(), [PaintCommand::ExpandedSvg(data)] if data == xml));
    let mut log = Log(Vec::new(), false);
    rec.replay(&mut log);
    assert_eq!(
        log.0,
        [format!("image Svg {{ gzip: false }} {}", xml.len())]
    );
    let (_, plain) = record(&font, 2, &PaintOptions::default());
    let mut plain_log = Log(Vec::new(), false);
    plain.replay(&mut plain_log);
    assert_eq!(log.0, plain_log.0);
    let (invalid, rec) = record(&font, 3, &PaintOptions::default());
    assert_eq!(invalid, Painted::None);
    assert!(rec.commands().is_empty());
}

/// The document size limit of ADR 0181, as in HarfBuzz 15.1.0.
const LIMIT: usize = 16 << 20;

/// A font whose glyph `g` (from 1) has the SVG document `docs[g - 1]`.
fn svg_font(docs: Vec<Vec<u8>>) -> Vec<u8> {
    let records: Vec<_> = (1u16..).zip(docs).map(|(g, doc)| (g, g, doc)).collect();
    glyph_font_with(
        &vec![Vec::new(); records.len() + 1],
        false,
        false,
        vec![(b"SVG ", svg_table(&records))],
    )
}

/// `<svg/>` padded with spaces to `size` bytes.
fn padded_svg(size: usize) -> Vec<u8> {
    let mut doc = b"<svg/>".to_vec();
    doc.resize(size, b' ');
    doc
}

fn paint_log(font: &Font<'_>, glyph: u32) -> (Painted, Vec<String>) {
    let mut log = Log(Vec::new(), false);
    let painted = paint(
        font,
        glyph,
        &PaintOptions::default(),
        &mut Scratch::default(),
        &mut log,
    );
    (painted, log.0)
}

#[test]
fn adr0181_i1_i2_document_size_limit() {
    let bytes = svg_font(vec![
        padded_svg(LIMIT),
        padded_svg(LIMIT + 1),
        gzip::gzip_run(b"<svg/>", b' ', LIMIT - 6, true),
        gzip::gzip_run(b"<svg/>", b' ', LIMIT + 1 - 6, true),
    ]);
    let font = Font::new(&bytes, 0).unwrap();
    // I1: documents of 16,777,216 bytes are painted, plain or expanded.
    let image = format!("image Svg {{ gzip: false }} {LIMIT}");
    assert_eq!(paint_log(&font, 1), (Painted::Svg, vec![image.clone()]));
    assert_eq!(paint_log(&font, 3), (Painted::Svg, vec![image]));
    let (painted, rec) = record(&font, 3, &PaintOptions::default());
    assert_eq!(painted, Painted::Svg);
    assert!(matches!(rec.commands(), [PaintCommand::ExpandedSvg(d)] if d.len() == LIMIT));
    // I2: one byte more is not painted.
    assert_eq!(paint_log(&font, 2), (Painted::None, Vec::new()));
    assert_eq!(paint_log(&font, 4), (Painted::None, Vec::new()));
    let (painted, rec) = record(&font, 4, &PaintOptions::default());
    assert_eq!(painted, Painted::None);
    assert!(rec.commands().is_empty());
}

#[test]
fn adr0181_i2_falls_back_to_bitmaps() {
    let png = png_header(20, 30);
    let image = Buf::new()
        .bytes(&[30, 20, 2, 25, 22])
        .u32(png.len() as u32)
        .bytes(&png)
        .done();
    let data = Buf::new().u16(3).u16(0).bytes(&image).done();
    let loc = cblc(
        3,
        &[SizeSpec {
            ppem_x: 109,
            ppem_y: 109,
            bit_depth: 32,
            start_glyph: 1,
            end_glyph: 2,
            subtables: vec![(
                1,
                2,
                index_offsets(1, 17, 4, &[0, image.len() as u32, 2 * image.len() as u32]),
            )],
            ..SizeSpec::default()
        }],
    );
    let data = [data.as_slice(), &image].concat();
    let svg = svg_table(&[
        (1, 1, padded_svg(LIMIT + 1)),
        (2, 2, gzip::gzip_run(b"<svg/>", b' ', LIMIT + 1 - 6, false)),
    ]);
    let bytes = glyph_font_with(
        &[Vec::new(), Vec::new(), Vec::new()],
        false,
        false,
        vec![(b"CBDT", data), (b"CBLC", loc), (b"SVG ", svg)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    for glyph in [1, 2] {
        assert_eq!(
            paint_log(&font, glyph),
            (Painted::Cbdt, vec!["image Png 29".to_string()])
        );
    }
}

#[test]
fn adr0430_i2_svg_document_and_color_tables_parity() {
    let svg = svg_table(&[
        (1, 2, b"<svg id='a'/>".to_vec()),
        (4, 4, Vec::new()),
        (5, 6, b"<svg id='b'/>".to_vec()),
    ]);
    let bytes = glyph_font_with(&vec![Vec::new(); 8], false, false, vec![(b"SVG ", svg)]);
    let font = Font::new(&bytes, 0).unwrap();
    let tables = sofel_color::ColorTables::new(&font);
    for g in 0..8 {
        assert_eq!(sofel_color::svg_document(&font, g), tables.svg_document(g));
    }
    assert_eq!(sofel_color::svg_document(&font, 0), None);
    let doc1 = sofel_color::svg_document(&font, 2).unwrap();
    assert_eq!(doc1.data, b"<svg id='a'/>");
    assert_eq!((doc1.index, doc1.start_glyph, doc1.end_glyph), (0, 1, 2));
    assert_eq!(sofel_color::svg_document(&font, 4), None);
    let doc2 = sofel_color::svg_document(&font, 5).unwrap();
    assert_eq!(doc2.data, b"<svg id='b'/>");
    assert_eq!((doc2.index, doc2.start_glyph, doc2.end_glyph), (2, 5, 6));

    let no_svg_bytes = glyph_font_with(&vec![Vec::new(); 2], false, false, Vec::new());
    let no_svg = Font::new(&no_svg_bytes, 0).unwrap();
    assert_eq!(sofel_color::svg_document(&no_svg, 0), None);
    assert_eq!(sofel_color::ColorTables::new(&no_svg).svg_document(0), None);
}

#[test]
fn adr0430_i4_colr_extents_and_index_paint_parity() {
    let v0_layers = [(1u16, 0u16), (2, u16::MAX)];
    let paints = vec![
        with_child(paint_glyph(1), solid(0, 0x4000)),
        with_child(paint_glyph(2), solid(0, 0x2000)),
    ];
    let colr = colr_v1(
        &[(1, 0, 2)],
        &v0_layers,
        &paints,
        &[(2, 0), (3, 1)],
        &[],
        &[],
    );
    let cpal = cpal(1, &[0], &[RED], None);
    let glyphs = vec![
        Vec::new(),
        square(10, 20, 110, 220),
        square(-30, -40, 50, 60),
        Vec::new(),
    ];
    let bytes = glyph_font_with(
        &glyphs,
        false,
        false,
        vec![(b"COLR", colr), (b"CPAL", cpal)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let tables = sofel_color::ColorTables::new(&font);
    let index = sofel_color::ColorIndex::new(&tables);
    let scale = sofel_outline::font::HbScale::unscaled(&font);
    let mut scratch = Scratch::default();
    let options = PaintOptions::default();

    for g in 0..4 {
        let mut rec_tables = Recording::new();
        let mut rec_index = Recording::new();
        let pt = tables.paint(
            font.default_instance(),
            g,
            &options,
            &mut scratch,
            &mut rec_tables,
        );
        let pi = index.paint(
            &tables,
            font.default_instance(),
            g,
            &options,
            &mut scratch,
            &mut rec_index,
        );
        assert_eq!(pt, pi, "glyph {g}");
        assert_eq!(rec_tables.commands(), rec_index.commands(), "glyph {g}");

        let et = tables.scaled_glyph_extents(&outlines, g, &scale, &mut scratch);
        let ei = index.scaled_glyph_extents(&tables, &outlines, g, &scale, &mut scratch);
        assert_eq!(et, ei, "extents glyph {g}");
    }
    assert_eq!(
        tables.glyph_extents(&outlines, 1, &mut scratch),
        Some(GlyphExtents {
            x_bearing: -30,
            y_bearing: 220,
            width: 140,
            height: -260,
        })
    );
}

fn adr0434_mixed_font(v1_valid: bool) -> Vec<u8> {
    let comp_glyph = composite_glyph(
        &[comp(1, Args::Xy(15, 25)), comp(2, Args::Xy(-5, 10))],
        [-35, -30, 125, 245],
        false,
    );
    let glyphs = vec![
        Vec::new(),
        square(10, 20, 110, 220),
        square(-30, -40, 50, 60),
        comp_glyph,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ];
    let v0_layers = [(1u16, 0u16), (3, u16::MAX)];
    let paint0 = if v1_valid {
        with_child(paint_glyph(3), solid(0, 0x4000))
    } else {
        // Truncated PaintLinearGradient -> v1_fits() is false.
        vec![4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    };
    let paint1 = if v1_valid {
        with_child(paint_glyph(1), solid(0, 0x2000))
    } else {
        vec![4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    };
    let clip_box = Buf::new().u8(1).i16(-10).i16(-20).i16(150).i16(250).done();
    let colr = colr_v1(
        &[(4, 0, 2), (5, 0, 2)],
        &v0_layers,
        &[paint0, paint1],
        &[(5, 0), (6, 1)],
        &[],
        &[(6, 6, clip_box)],
    );
    let cpal = cpal(1, &[0], &[RED], None);
    glyph_font_with(
        &glyphs,
        false,
        false,
        vec![(b"COLR", colr), (b"CPAL", cpal)],
    )
}

#[test]
fn adr0434_i1_colr_extents_parity_with_reused_scratch() {
    let mut scratch = Scratch::default();
    for valid in [true, false] {
        let bytes = adr0434_mixed_font(valid);
        let font = Font::new(&bytes, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let tables = sofel_color::ColorTables::new(&font);
        let index = sofel_color::ColorIndex::new(&tables);
        let scale = sofel_outline::font::HbScale::unscaled(&font);

        for _pass in 0..3 {
            for g in 0..8 {
                let expected = sofel_color::scaled_glyph_extents(
                    &outlines,
                    g,
                    &scale,
                    &mut Scratch::default(),
                );
                let from_tables = tables.scaled_glyph_extents(&outlines, g, &scale, &mut scratch);
                let from_index =
                    index.scaled_glyph_extents(&tables, &outlines, g, &scale, &mut scratch);
                assert_eq!(from_tables, expected, "valid={valid} glyph={g}");
                assert_eq!(from_index, expected, "valid={valid} glyph={g}");
            }
        }
    }
}

#[test]
fn adr0434_i2_paint_colr_v0_v1_parity_across_reused_scratch() {
    let mut scratch = Scratch::default();
    let options = PaintOptions::default();
    for valid in [true, false] {
        let bytes = adr0434_mixed_font(valid);
        let font = Font::new(&bytes, 0).unwrap();
        let tables = sofel_color::ColorTables::new(&font);
        let index = sofel_color::ColorIndex::new(&tables);

        for _pass in 0..3 {
            for g in 0..8 {
                let mut rec_direct = Recording::new();
                let mut rec_tables = Recording::new();
                let mut rec_index = Recording::new();
                let p_direct = sofel_color::paint_recording(
                    &font,
                    g,
                    &options,
                    &mut Scratch::default(),
                    &mut rec_direct,
                );
                let p_tables = tables.paint_recording_at(
                    font.default_instance(),
                    g,
                    &options,
                    &mut scratch,
                    &mut rec_tables,
                );
                let p_index = index.paint(
                    &tables,
                    font.default_instance(),
                    g,
                    &options,
                    &mut scratch,
                    &mut rec_index,
                );
                assert_eq!(p_tables, p_direct, "valid={valid} glyph={g}");
                assert_eq!(p_index, p_direct, "valid={valid} glyph={g}");
                assert_eq!(
                    rec_tables.commands(),
                    rec_direct.commands(),
                    "valid={valid} glyph={g}"
                );
                assert_eq!(
                    rec_index.commands(),
                    rec_direct.commands(),
                    "valid={valid} glyph={g}"
                );
            }
        }
    }
}
