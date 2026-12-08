//! The limits on TrueType loops and negative jumps in the font program
//! (root ADR 0180).

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::{Font, read::GlyphId};
use sofel_outline::{HintMode, HintTarget, OutlineError, Outlines, Scratch};

/// maxp 1.0 with room for `points` points, one function and the programs.
fn maxp(glyphs: u16, points: u16) -> Vec<u8> {
    Buf::new()
        .u32(0x0001_0000)
        .u16(glyphs)
        .u16(points) // maxPoints
        .u16(1) // maxContours
        .u16(0) // maxCompositePoints
        .u16(0) // maxCompositeContours
        .u16(2) // maxZones
        .u16(0) // maxTwilightPoints
        .u16(0) // maxStorage
        .u16(2) // maxFunctionDefs
        .u16(0) // maxInstructionDefs
        .u16(64) // maxStackElements
        .u16(0xffff) // maxSizeOfInstructions
        .u16(0) // maxComponentElements
        .u16(0) // maxComponentDepth
        .done()
}

/// A font of `glyphs` glyphs whose glyph 1 is a square with `program`.
fn font(glyphs: u16, fpgm: &[u8], program: &[u8]) -> Vec<u8> {
    use Pt::On;
    let square = simple_glyph(
        &[&[On(100, 0), On(100, 700), On(600, 700), On(600, 0)]],
        false,
        program,
    );
    let outlines: Vec<Vec<u8>> = (0..glyphs)
        .map(|gid| if gid == 1 { square.clone() } else { Vec::new() })
        .collect();
    let (glyf, loca) = glyf_loca(&outlines, true);
    let metrics: Vec<(u16, i16)> = vec![(700, 100); usize::from(glyphs)];
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (
            b"head",
            head(HeadSpec {
                index_to_loc_format: 1,
                ..Default::default()
            }),
        ),
        (b"hhea", hhea(glyphs)),
        (b"hmtx", hmtx(&metrics, &[])),
        (b"maxp", maxp(glyphs, 4)),
        (b"glyf", glyf),
        (b"loca", loca),
        (b"fpgm", fpgm.to_vec()),
    ];
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

/// Counts down from `start` and jumps back while the count is not zero,
/// so it takes `start - 1` negative jumps.
fn countdown(start: u16) -> Vec<u8> {
    let [high, low] = start.to_be_bytes();
    // PUSHW start; L: PUSHB 1; SUB; DUP; PUSHW -8; SWAP; JROT L
    vec![
        0xb8, high, low, 0xb0, 1, 0x61, 0x20, 0xb8, 0xff, 0xf8, 0x23, 0x78,
    ]
}

fn load(data: &[u8]) -> Result<(), OutlineError> {
    let font = Font::new(data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    outlines
        .load_with_hint(
            GlyphId(1),
            16,
            HintMode::NativeV40,
            HintTarget::Normal,
            &mut scratch,
        )
        .map(|_| ())
}

#[test]
fn adr0180_i5_stopped_font_programs_fail_the_size() {
    // 100 glyphs and no cvt: M for the font program is 300.
    assert_eq!(load(&font(100, &countdown(301), &[0x00])), Ok(()));
    assert_eq!(
        load(&font(100, &countdown(302), &[0x00])),
        Err(OutlineError::InvalidOutline)
    );
    // LOOPCALL: the sum of the counts against the same M.
    let mut loops = vec![0xb0, 0, 0x2c, 0x2d];
    loops.extend([0xb8, 0x01, 0x2c, 0xb0, 0, 0x2a]);
    assert_eq!(load(&font(100, &loops, &[0x00])), Ok(()));
    loops.extend([0xb1, 1, 0, 0x2a]);
    assert_eq!(
        load(&font(100, &loops, &[0x00])),
        Err(OutlineError::InvalidOutline)
    );
    // Two glyphs cap M at 200.
    assert_eq!(load(&font(2, &countdown(201), &[0x00])), Ok(()));
    assert_eq!(
        load(&font(2, &countdown(202), &[0x00])),
        Err(OutlineError::InvalidOutline)
    );
}
