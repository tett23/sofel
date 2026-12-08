//! Which limit of root ADR 0179 stops a load.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

#[path = "../tests/support/adr0179_fonts.rs"]
mod fonts;

use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::GlyphId;
use sofel_geom::FnPen;

use crate::outline_limits::Limit;
use crate::{HintMode, HintTarget, OutlineError, Outlines, Scale, Scratch};

/// What drawing `glyph` unscaled returns, and the limit that stopped it.
fn draw(bytes: &[u8], glyph: u32) -> (Result<(), OutlineError>, Option<Limit>) {
    let font = Font::new(bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    let result = outlines
        .draw(
            GlyphId(glyph),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|_| {}),
        )
        .map(|_| ());
    (result, scratch.limit())
}

/// The same through the native hinter at 16 ppem.
fn hinted(bytes: &[u8], glyph: u32) -> (Result<(), OutlineError>, Option<Limit>) {
    let font = Font::new(bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    let result = outlines
        .load_with_hint(
            GlyphId(glyph),
            16,
            HintMode::NativeV40,
            HintTarget::Normal,
            &mut scratch,
        )
        .map(|_| ());
    (result, scratch.limit())
}

fn both(bytes: &[u8], glyph: u32) -> Vec<(Result<(), OutlineError>, Option<Limit>)> {
    alloc::vec![draw(bytes, glyph), hinted(bytes, glyph)]
}

#[test]
fn adr0179_i3_composite_edge_limit() {
    let edges = |font: &[u8], want: Result<(), OutlineError>, limit: Option<Limit>| {
        for got in both(font, 1) {
            assert_eq!(got, (want, limit));
        }
    };
    let stopped = (
        Err(OutlineError::InvalidComposite),
        Some(Limit::ComponentEdges),
    );
    // One composite that refers to many components.
    edges(&fonts::flat_edges(fonts::MAX_EDGES), Ok(()), None);
    edges(
        &fonts::flat_edges(fonts::MAX_EDGES + 1),
        stopped.0,
        stopped.1,
    );
    // A chain: 2 + 2 * 8190 + extra edges.
    edges(&fonts::chain_edges(2), Ok(()), None);
    edges(&fonts::chain_edges(3), stopped.0, stopped.1);
}

#[test]
fn adr0179_i1_i2_point_limit_reasons() {
    let pair = |first: usize, second: usize| {
        fonts::glyf_font(&[
            Vec::new(),
            fonts::composite(&[2, 3]),
            fonts::simple(&[first]),
            fonts::simple(&[second]),
        ])
    };
    let points = (Err(OutlineError::InvalidOutline), Some(Limit::Points));
    let cff_points = (Err(OutlineError::InvalidCharString), Some(Limit::Points));
    let simple = |n: usize| fonts::glyf_font(&[Vec::new(), fonts::simple(&[n])]);
    let cff = |charstring: Vec<u8>| fonts::cff_font(&[charstring], &[]);
    let rows = [
        (simple(65531), (Ok(()), None)),
        (simple(65532), points),
        // sofel-read rejects 0xFFF contours before any limit, as
        // FreeType's `Invalid_Outline` does.
        (
            fonts::glyf_font(&[Vec::new(), fonts::simple(&[1; 4095])]),
            (Err(OutlineError::InvalidOutline), None),
        ),
        (pair(32766, 32765), (Ok(()), None)),
        (pair(32766, 32766), points),
        (cff(fonts::cff_points(65534)), (Ok(()), None)),
        (cff(fonts::cff_points(65536)), cff_points),
        // Every contour FreeType's builder keeps holds two points or more,
        // so the point limit stops a CFF glyph before the contour limit.
        (cff(fonts::cff_contours(65536)), cff_points),
    ];
    for (index, (font, want)) in rows.iter().enumerate() {
        assert_eq!(draw(font, 1), *want, "row {index}");
    }
}

#[test]
fn adr0179_i3_i5_chain_limit_reasons() {
    let edges = (
        Err(OutlineError::InvalidComposite),
        Some(Limit::ComponentEdges),
    );
    for font in [
        fonts::chain(16, false),
        fonts::chain(60, false),
        fonts::chain(60, true),
    ] {
        for got in both(&font, 1) {
            assert_eq!(got, edges);
        }
    }
    let cff = fonts::cff_d4_k8();
    assert_eq!(
        draw(&cff, 1),
        (Err(OutlineError::InvalidCharString), Some(Limit::Points))
    );
}
