//! The C ABI of sofel ADR 0104: the stoppable decomposition
//! `sofel_outline_decompose_until` (I3 on every glyph of the comparison
//! fonts, I4 on built fonts) and the charmap numbers the lookups refuse
//! (I5). I1 and I2 are in sofel-conformance's `tests/ft_charmap_lookup.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::undocumented_unsafe_blocks,
    clippy::cast_possible_truncation,
    clippy::arithmetic_side_effects
)]

use core::ffi::c_void;
use std::path::{Path, PathBuf};

use sofel_capi::*;

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code, clippy::all)]
mod build;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A drawing command and its points.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Cmd {
    Move(i32, i32),
    Line(i32, i32),
    Quad(i32, i32, i32, i32),
    Cubic(i32, i32, i32, i32, i32, i32),
    Close,
}

/// What the pens record, and the result to return at each command.
#[derive(Default)]
struct Rec {
    cmds: Vec<Cmd>,
    /// (index of the command, value to return there).
    stop: Option<(usize, i32)>,
}

impl Rec {
    fn push(&mut self, c: Cmd) -> i32 {
        self.cmds.push(c);
        match self.stop {
            Some((k, v)) if k + 1 == self.cmds.len() => v,
            _ => 0,
        }
    }
}

fn rec<'a>(user: *mut c_void) -> &'a mut Rec {
    unsafe { &mut *user.cast::<Rec>() }
}

extern "C" fn move_to(u: *mut c_void, x: i32, y: i32) {
    rec(u).push(Cmd::Move(x, y));
}
extern "C" fn line_to(u: *mut c_void, x: i32, y: i32) {
    rec(u).push(Cmd::Line(x, y));
}
extern "C" fn quad_to(u: *mut c_void, cx: i32, cy: i32, x: i32, y: i32) {
    rec(u).push(Cmd::Quad(cx, cy, x, y));
}
extern "C" fn cubic_to(u: *mut c_void, a: i32, b: i32, c: i32, d: i32, x: i32, y: i32) {
    rec(u).push(Cmd::Cubic(a, b, c, d, x, y));
}
extern "C" fn close(u: *mut c_void) {
    rec(u).push(Cmd::Close);
}

extern "C" fn move_to_until(u: *mut c_void, x: i32, y: i32) -> i32 {
    rec(u).push(Cmd::Move(x, y))
}
extern "C" fn line_to_until(u: *mut c_void, x: i32, y: i32) -> i32 {
    rec(u).push(Cmd::Line(x, y))
}
extern "C" fn quad_to_until(u: *mut c_void, cx: i32, cy: i32, x: i32, y: i32) -> i32 {
    rec(u).push(Cmd::Quad(cx, cy, x, y))
}
extern "C" fn cubic_to_until(
    u: *mut c_void,
    a: i32,
    b: i32,
    c: i32,
    d: i32,
    x: i32,
    y: i32,
) -> i32 {
    rec(u).push(Cmd::Cubic(a, b, c, d, x, y))
}
extern "C" fn close_until(u: *mut c_void) -> i32 {
    rec(u).push(Cmd::Close)
}

/// The commands of `sofel_outline_decompose`.
fn decompose(scratch: *const SofelOutlineScratch, dx: i32, dy: i32, k: i32) -> (i32, Vec<Cmd>) {
    let mut r = Rec::default();
    let s = unsafe {
        sofel_outline_decompose(
            scratch,
            dx,
            dy,
            k,
            Some(move_to),
            Some(line_to),
            Some(quad_to),
            Some(cubic_to),
            Some(close),
            (&raw mut r).cast(),
        )
    };
    (s, r.cmds)
}

/// The status, `*pen_result` (-99 when not written) and commands of
/// `sofel_outline_decompose_until`, with the pen returning `stop`.
fn decompose_until(
    scratch: *const SofelOutlineScratch,
    dx: i32,
    dy: i32,
    k: i32,
    stop: Option<(usize, i32)>,
) -> (i32, i32, Vec<Cmd>) {
    let mut r = Rec {
        stop,
        ..Rec::default()
    };
    let mut pen_result = -99;
    let s = unsafe {
        sofel_outline_decompose_until(
            scratch,
            dx,
            dy,
            k,
            Some(move_to_until),
            Some(line_to_until),
            Some(quad_to_until),
            Some(cubic_to_until),
            Some(close_until),
            (&raw mut r).cast(),
            &mut pen_result,
        )
    };
    (s, pen_result, r.cmds)
}

/// The fonts of the FreeType comparison that are sfnt files.
fn comparison_fonts(testdata: &Path) -> Vec<PathBuf> {
    let hb = testdata.join("harfbuzz/test");
    let mut dirs = vec![hb.join("subset/data/fonts")];
    if let Ok(entries) = std::fs::read_dir(hb.join("shape/data")) {
        dirs.extend(entries.flatten().map(|e| e.path().join("fonts")));
    }
    let mut out: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|entries| entries.flatten().map(|e| e.path()))
        .filter(|p| {
            std::fs::read(p)
                .ok()
                .and_then(|b| b.first_chunk::<4>().copied())
                .is_some_and(|h| [*b"\0\x01\0\0", *b"OTTO", *b"true", *b"ttcf"].contains(&h))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn adr0104_i3_decompose_until_matches_decompose_on_every_glyph() {
    let testdata = std::env::var_os("SOFEL_TESTDATA")
        .map_or_else(|| root().join("target/testdata"), PathBuf::from);
    let fonts = comparison_fonts(&testdata);
    if fonts.is_empty() {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "no test data; run scripts/fetch-testdata.sh"
        );
        eprintln!("no test data; skipped");
        return;
    }
    let scratch = sofel_outline_scratch_create();
    let (mut glyphs, mut commands, mut empty) = (0usize, 0usize, 0usize);
    for path in &fonts {
        let bytes = std::fs::read(path).unwrap();
        let mut error = 0;
        let font = unsafe { sofel_font_create(bytes.as_ptr(), bytes.len(), 0, &mut error) };
        if font.is_null() {
            continue;
        }
        let mut count = 0u32;
        assert_eq!(unsafe { sofel_font_num_glyphs(font, &mut count) }, OK);
        for g in 0..count {
            let (mut cbox, mut overlap) = ([0i32; 4], 0u32);
            let s = unsafe {
                sofel_outline_load(
                    font,
                    core::ptr::null(),
                    g,
                    0,
                    0,
                    0,
                    scratch,
                    cbox.as_mut_ptr(),
                    &mut overlap,
                )
            };
            if s != OK {
                continue;
            }
            let (s0, want) = decompose(scratch, 0, 0, 1);
            let (s1, pen, got) = decompose_until(scratch, 0, 0, 1, None);
            let name = path.display();
            assert_eq!((s1, pen), (OK, 0), "{name}: glyph {g}");
            assert_eq!(s0, OK, "{name}: glyph {g}");
            assert_eq!(got, want, "{name}: glyph {g}");
            glyphs += 1;
            commands += got.len();
            empty += usize::from(got.is_empty());
        }
        unsafe { sofel_font_destroy(font) };
    }
    unsafe { sofel_outline_scratch_destroy(scratch) };
    eprintln!(
        "{} fonts, {glyphs} glyphs, {commands} commands, {empty} empty",
        fonts.len()
    );
    assert!(
        glyphs > 10_000 && empty > 0,
        "{glyphs} glyphs, {empty} empty"
    );
}

/// A glyf font: glyph 0 empty, glyph 1 two contours (a triangle and a
/// curved one).
fn built_font() -> Vec<u8> {
    use build::Pt::{Off, On};
    build::glyph_font(
        &[
            Vec::new(),
            build::simple_glyph(
                &[
                    &[On(0, 0), On(0, 700), On(500, 0)],
                    &[On(600, 0), Off(700, 300), On(800, 0)],
                ],
                false,
                &[],
            ),
        ],
        false,
        false,
    )
}

#[test]
fn adr0104_i3_i4_decompose_until_stops_where_the_pen_says() {
    let bytes = built_font();
    let mut error = 0;
    let font = unsafe { sofel_font_create(bytes.as_ptr(), bytes.len(), 0, &mut error) };
    assert!(!font.is_null());
    let scratch = sofel_outline_scratch_create();
    let load = |g: u32| {
        let (mut cbox, mut overlap) = ([0i32; 4], 0u32);
        unsafe {
            sofel_outline_load(
                font,
                core::ptr::null(),
                g,
                0,
                0,
                0,
                scratch,
                cbox.as_mut_ptr(),
                &mut overlap,
            )
        }
    };
    // I3: a glyph without outline calls no pen.
    assert_eq!(load(0), OK);
    assert_eq!(decompose_until(scratch, 0, 0, 1, None), (OK, 0, Vec::new()));

    assert_eq!(load(1), OK);
    let (_, all) = decompose(scratch, 100, -50, 4);
    assert_eq!(all.len(), 9, "{all:?}");
    assert_eq!(
        decompose_until(scratch, 100, -50, 4, None),
        (OK, 0, all.clone())
    );
    // I4: stop at the first, a middle and the last command.
    for (k, v) in [(0usize, 1), (4, 7), (all.len() - 1, -5)] {
        let (s, pen, got) = decompose_until(scratch, 100, -50, 4, Some((k, v)));
        assert_eq!((s, pen), (OK, v), "stop at {k}");
        assert_eq!(got, all[..=k].to_vec(), "stop at {k}");
    }
    assert_eq!(all[0], Cmd::Move(400, -200));
    assert_eq!(all[all.len() - 1], Cmd::Close);

    // NULL arguments are errors, and *pen_result is not written then.
    let mut pen_result = -99;
    let s = unsafe {
        sofel_outline_decompose_until(
            scratch,
            0,
            0,
            1,
            Some(move_to_until),
            Some(line_to_until),
            Some(quad_to_until),
            Some(cubic_to_until),
            Some(close_until),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        )
    };
    assert_eq!(s, ERROR_NULL);
    let s = unsafe {
        sofel_outline_decompose_until(
            scratch,
            0,
            0,
            1,
            None,
            Some(line_to_until),
            Some(quad_to_until),
            Some(cubic_to_until),
            Some(close_until),
            core::ptr::null_mut(),
            &mut pen_result,
        )
    };
    assert_eq!((s, pen_result), (ERROR_NULL, -99));
    unsafe {
        sofel_outline_scratch_destroy(scratch);
        sofel_font_destroy(font);
    }
}

#[test]
fn adr0108_i1_refused_charmap_numbers_leave_the_outputs() {
    use build::*;
    for (wide, format) in [(false, 14), (true, 15)] {
        let uvs = cmap14_15(
            wide,
            &[Uvs {
                selector: 0xFE00,
                defaults: Some(vec![(0x41, 0)]),
                mappings: None,
            }],
        );
        // glyph_font's cmap, with a format 14 or 15 record before it.
        let base = glyph_font(&[Vec::new(), Vec::new()], false, false);
        let sfnt = sofel_font::read::sfnt::Sfnt::new(&base).unwrap();
        let mut tables: Vec<(&[u8; 4], Vec<u8>)> =
            [b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp"]
                .into_iter()
                .map(|t| {
                    (
                        t,
                        sfnt.table(sofel_font::read::Tag::new(t)).unwrap().to_vec(),
                    )
                })
                .collect();
        tables.push((
            b"cmap",
            cmap(&[
                (0, 5, uvs),
                (
                    3,
                    1,
                    cmap4(&[seg(0x41, 0x41, 1 - 0x41), seg(0xFFFF, 0xFFFF, 1)]),
                ),
            ]),
        ));
        tables.sort_by_key(|(t, _)| **t);
        let bytes = build::sfnt(&tables);
        let mut error = 0;
        let font = unsafe { sofel_font_create(bytes.as_ptr(), bytes.len(), 0, &mut error) };
        assert!(!font.is_null());
        let mut len = 0usize;
        let mut maps = [0i32; 6];
        assert_eq!(
            unsafe { sofel_font_ft_charmaps(font, maps.as_mut_ptr(), 2, &mut len) },
            OK
        );
        assert_eq!((len, maps), (2, [0, 5, format, 3, 1, 4]));
        for charmap in [0usize, 2, usize::MAX] {
            let (mut glyph, mut next) = (77u32, 77u32);
            let s = unsafe { sofel_font_ft_charmap_glyph(font, charmap, 0x41, &mut glyph) };
            assert_eq!(
                (s, glyph),
                (ERROR_INVALID_ARGUMENT, 77),
                "charmap {charmap}"
            );
            let s = unsafe { sofel_font_ft_charmap_next(font, charmap, 0, &mut next, &mut glyph) };
            assert_eq!(
                (s, next, glyph),
                (ERROR_INVALID_ARGUMENT, 77, 77),
                "charmap {charmap}"
            );
        }
        // The (3, 1) charmap: found, not found, and nothing after the last.
        let (mut glyph, mut next) = (77u32, 77u32);
        assert_eq!(
            unsafe { sofel_font_ft_charmap_glyph(font, 1, 0x41, &mut glyph) },
            OK
        );
        assert_eq!(glyph, 1);
        glyph = 77;
        let s = unsafe { sofel_font_ft_charmap_glyph(font, 1, 0x42, &mut glyph) };
        assert_eq!((s, glyph), (ERROR_NOT_FOUND, 77));
        assert_eq!(
            unsafe { sofel_font_ft_charmap_next(font, 1, 0, &mut next, &mut glyph) },
            OK
        );
        assert_eq!((next, glyph), (0x41, 1));
        let (mut glyph, mut next) = (77u32, 77u32);
        for code in [0x41, u32::MAX] {
            let s = unsafe { sofel_font_ft_charmap_next(font, 1, code, &mut next, &mut glyph) };
            assert_eq!((s, next, glyph), (ERROR_NOT_FOUND, 77, 77), "after {code}");
        }
        let s = unsafe { sofel_font_ft_charmap_glyph(core::ptr::null(), 1, 0x41, &mut glyph) };
        assert_eq!(s, ERROR_NULL);
        let s = unsafe { sofel_font_ft_charmap_glyph(font, 1, 0x41, core::ptr::null_mut()) };
        assert_eq!(s, ERROR_NULL);
        let s =
            unsafe { sofel_font_ft_charmap_next(font, 1, 0, core::ptr::null_mut(), &mut glyph) };
        assert_eq!(s, ERROR_NULL);
        unsafe { sofel_font_destroy(font) };
    }
}

#[test]
fn adr0108_i2_stopped_decomposition_ignores_a_broken_outline_after_it() {
    use build::Pt::{Cubic, Off, On};
    // Extended glyf: glyph 1 is a triangle, then a contour whose quadratic
    // run meets a cubic control point, which decomposition refuses.
    let bytes = build::glyph_font(
        &[
            Vec::new(),
            build::simple_glyph(
                &[
                    &[On(0, 0), On(0, 700), On(500, 0)],
                    &[Off(600, 0), Cubic(700, 300), On(800, 0)],
                ],
                false,
                &[],
            ),
        ],
        false,
        true,
    );
    let mut error = 0;
    let font = unsafe { sofel_font_create(bytes.as_ptr(), bytes.len(), 0, &mut error) };
    assert!(!font.is_null());
    let scratch = sofel_outline_scratch_create();
    let (mut cbox, mut overlap) = ([0i32; 4], 0u32);
    let loaded = unsafe {
        sofel_outline_load(
            font,
            core::ptr::null(),
            1,
            0,
            0,
            0,
            scratch,
            cbox.as_mut_ptr(),
            &mut overlap,
        )
    };
    assert_eq!(loaded, OK);
    // Without a stop the broken contour is an error, and *pen_result stays.
    let (s, pen, _) = decompose_until(scratch, 0, 0, 1, None);
    assert_eq!((s, pen), (ERROR_INVALID_OUTLINE, -99));
    // Stopping at the first command, or at the last good one, hides it.
    for (k, v) in [(0usize, 1), (3, -5)] {
        let (s, pen, got) = decompose_until(scratch, 0, 0, 1, Some((k, v)));
        assert_eq!((s, pen), (OK, v), "stop at {k}");
        assert_eq!(got.len(), k + 1, "stop at {k}");
    }
    unsafe {
        sofel_outline_scratch_destroy(scratch);
        sofel_font_destroy(font);
    }
}
