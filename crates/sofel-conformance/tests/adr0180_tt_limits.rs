//! TrueType glyph programs stopped by FreeType's loop, jump and
//! instruction limits load the points that FreeType's non-pedantic
//! hinting returns (root ADR 0180 I4).

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::arithmetic_side_effects
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_conformance::paths;
use sofel_font::{Font, read::GlyphId};
use sofel_outline::{HintMode, HintTarget, Outlines, Scratch};
use std::{fmt::Write, path::PathBuf, process::Command, time::Instant};

/// maxp 1.0 with room for `points` points, two functions and the programs.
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

/// A font of two glyphs, no cvt and the font program `fpgm`, whose glyph 1
/// is one contour of `points` points with the glyph program `program`.
fn font(points: u16, fpgm: &[u8], program: &[u8]) -> Vec<u8> {
    let contour: Vec<Pt> = (0..i32::from(points))
        .map(|i| Pt::On((i * 37 % 1000) as i16, (i * 53 % 700) as i16))
        .collect();
    let glyphs = [Vec::new(), simple_glyph(&[&contour], false, program)];
    let (glyf, loca) = glyf_loca(&glyphs, true);
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (
            b"head",
            head(HeadSpec {
                index_to_loc_format: 1,
                ..Default::default()
            }),
        ),
        (b"hhea", hhea(2)),
        (b"hmtx", hmtx(&[(700, 0), (700, 0)], &[])),
        (b"maxp", maxp(2, points)),
        (b"glyf", glyf),
        (b"loca", loca),
        (b"fpgm", fpgm.to_vec()),
    ];
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

/// SHPIX point 0 by `distance` along the freedom vector.
fn shift(distance: u8) -> [u8; 4] {
    [0xb1, 0, distance, 0x38]
}

/// LOOPCALL function `function` `count` times.
fn loopcall(function: u8, count: u16) -> Vec<u8> {
    let [high, low] = count.to_be_bytes();
    vec![0xb8, high, low, 0xb0, function, 0x2a]
}

/// Function 1 shifts point 0 by 1/64.
fn shift_function() -> Vec<u8> {
    [&[0xb0, 1, 0x2c][..], &shift(1), &[0x2d]].concat()
}

/// Shifts point 0 by 1/64 `start` times, jumping back `start - 1` times.
fn countdown(start: u8) -> Vec<u8> {
    // PUSHB start; L: SHPIX 1; PUSHB 1; SUB; DUP; PUSHW -12; SWAP; JROT L
    [
        &[0xb0, start][..],
        &shift(1),
        &[0xb0, 1, 0x61, 0x20, 0xb8, 0xff, 0xf4, 0x23, 0x78],
    ]
    .concat()
}

struct Case {
    name: String,
    points: u16,
    fpgm: Vec<u8>,
    program: Vec<u8>,
    /// The six inputs of the ADR's measurements load within 0.1 s.
    timed: bool,
}

fn cases() -> Vec<Case> {
    // Eleven points and four phantoms, no cvt, two glyphs: M is 200.
    let boundary = |name: &str, fpgm: Vec<u8>, body: Vec<u8>| Case {
        name: name.into(),
        points: 11,
        fpgm,
        // SVTCA[y]; PUSHB 0; MDAP[0], since v40's backward compatibility
        // shifts only touched points; the body; SHPIX 64, which runs only if
        // nothing stopped.
        program: [&[0x00, 0xb0, 0, 0x2e][..], &body, &shift(64)].concat(),
        timed: false,
    };
    let mut cases = vec![
        boundary("loopcall 200", shift_function(), loopcall(1, 200)),
        boundary(
            "loopcall 199 + 1",
            shift_function(),
            [loopcall(1, 199), loopcall(1, 1)].concat(),
        ),
        boundary("loopcall 201", shift_function(), loopcall(1, 201)),
        boundary(
            "loopcall 200 + 1",
            shift_function(),
            [loopcall(1, 200), loopcall(1, 1)].concat(),
        ),
        boundary("jumps 200", Vec::new(), countdown(201)),
        boundary("jumps 201", Vec::new(), countdown(202)),
    ];
    // Function 0 shifts 100 times (200 instructions and ENDF); function 1
    // calls it 5000 times, past the 1,000,000 instructions.
    let calls = [
        &[0xb0, 0, 0x2c][..],
        &shift(1).repeat(100),
        &[0x2d, 0xb0, 1, 0x2c],
        &[0xb0, 0, 0x2b].repeat(5000),
        &[0x2d],
    ]
    .concat();
    cases.push(boundary("instructions", calls, vec![0xb0, 1, 0x2b]));
    for points in [1000, 10_000, 60_000] {
        cases.push(Case {
            name: format!("jmpr {points}"),
            points,
            fpgm: Vec::new(),
            // PUSHB 0; MDAP[0]; L: IUP[x]; PUSHW -4; JMPR L
            program: vec![0xb0, 0, 0x2e, 0x31, 0xb8, 0xff, 0xfc, 0x1c],
            timed: true,
        });
        cases.push(Case {
            name: format!("loopcall {points}"),
            points,
            // FDEF 0 { IUP[x] }
            fpgm: vec![0xb0, 0, 0x2c, 0x31, 0x2d],
            // PUSHB 0; MDAP[0]; then 31 times LOOPCALL function 0 32767 times.
            program: [&[0xb0, 0, 0x2e][..], &loopcall(0, 32767).repeat(31)].concat(),
            timed: true,
        });
    }
    cases
}

#[test]
fn adr0180_i4_stopped_glyph_programs_match_freetype() {
    paths::require(&paths::ft_dump(), "ft-dump").unwrap();
    let dir = std::env::temp_dir().join(format!("sofel-adr0180-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut problems = Vec::new();
    for case in cases() {
        let data = font(case.points, &case.fpgm, &case.program);
        let path: PathBuf = dir.join(format!("{}.ttf", case.name.replace(' ', "-")));
        std::fs::write(&path, &data).unwrap();
        let reference = Command::new(paths::ft_dump())
            .args(["--hint-slot", "16", "1", "v40", "normal"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            reference.status.success(),
            "{}: {}",
            case.name,
            String::from_utf8_lossy(&reference.stderr)
        );
        let font = Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let mut scratch = Scratch::default();
        let start = Instant::now();
        let loaded = outlines.load_with_hint(
            GlyphId(1),
            16,
            HintMode::NativeV40,
            HintTarget::Normal,
            &mut scratch,
        );
        let elapsed = start.elapsed();
        let Ok((_, advance)) = loaded else {
            problems.push(format!("{}: {loaded:?}", case.name));
            continue;
        };
        let mut actual = format!("advance {advance} 0\n");
        for (point, tag) in scratch.points().iter().zip(scratch.point_tags()) {
            writeln!(actual, "point {} {} {tag}", point.x, point.y).unwrap();
        }
        for end in scratch.contour_ends() {
            writeln!(actual, "end {end}").unwrap();
        }
        if actual != String::from_utf8(reference.stdout).unwrap() {
            problems.push(format!("{}: the points differ from FreeType", case.name));
        }
        // ADR 0180 A3 measures the release build.
        if case.timed && !cfg!(debug_assertions) && elapsed.as_secs_f64() > 0.1 {
            problems.push(format!("{}: {elapsed:?}", case.name));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(problems.is_empty(), "{problems:#?}");
}
