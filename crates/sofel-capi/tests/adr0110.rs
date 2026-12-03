//! Hinted loads on the common face through the C ABI (sofel ADR 0110):
//! `sofel_face_outline_load_native`, `sofel_face_autohint_cache_create`
//! and `sofel_face_outline_load_auto_hinted` give the same slots, control
//! boxes, overlap flags and advances as the Rust functions they call,
//! which `sofel-conformance` compares with FreeType.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use sofel_capi::*;
use sofel_font::read::GlyphId;
use sofel_font::{Face, FaceData};
use sofel_geom::{Command, Fixed, FnPen, Point, div_fix};
use sofel_outline::{
    AutoHintCache, HintProperties, HintTarget, OutlineError, Scale, Scratch,
    draw_cid_native_with_properties, draw_type1_native_with_properties, load_bare_cff_hinted,
    load_face_auto_hinted,
};

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;
#[path = "../../sofel-cli/tests/support/pfr.rs"]
#[allow(dead_code)]
mod pfr_fixture;
#[path = "../../sofel-type1/tests/support/type1_triangle.rs"]
mod triangle;

const TARGETS: [(u32, HintTarget); 5] = [
    (0, HintTarget::Normal),
    (1, HintTarget::Light),
    (2, HintTarget::Mono),
    (3, HintTarget::Lcd),
    (4, HintTarget::VerticalLcd),
];

const PPEMS: std::ops::RangeInclusive<u16> = 6..=24;

/// One bare CFF glyph: a 100-unit square at (100, 100).
const BARE_CFF: &[u8] = &[
    1, 0, 4, 4, 0, 1, 1, 1, 2, b'A', 0, 1, 1, 1, 3, 160, 17, 0, 0, 0, 0, 0, 2, 1, 1, 2, 14, 14,
    248, 136, 239, 239, 21, 239, 139, 5, 139, 239, 5, 14,
];

/// The layout of `sofel_hint_properties_t` (sofel.h), for setting the
/// fields that `sofel_hint_properties_default` fills.
#[repr(C)]
#[derive(Clone, Copy)]
struct Darkening {
    no_stem_darkening: u32,
    darkening_parameters: [i32; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Properties {
    autofitter: Darkening,
    cff: Darkening,
    type1: Darkening,
    t1cid: Darkening,
    increase_x_height: u32,
    fallback_script: u32,
    default_script: u32,
}

fn darkening(value: sofel_outline::PostScriptHintProperties) -> Darkening {
    Darkening {
        no_stem_darkening: u32::from(value.no_stem_darkening),
        darkening_parameters: value.darkening_parameters,
    }
}

impl From<&HintProperties> for Properties {
    fn from(value: &HintProperties) -> Self {
        Self {
            autofitter: darkening(value.autofitter),
            cff: darkening(value.cff),
            type1: darkening(value.type1),
            t1cid: darkening(value.t1cid),
            increase_x_height: value.increase_x_height,
            fallback_script: value.fallback_script.unwrap_or(u32::MAX),
            default_script: value.default_script.unwrap_or(u32::MAX),
        }
    }
}

/// A configuration: the Rust properties and whether C passes NULL for them.
struct Configuration {
    name: &'static str,
    rust: HintProperties,
    null: bool,
}

impl Configuration {
    fn c(&self) -> Option<Properties> {
        (!self.null).then(|| Properties::from(&self.rust))
    }
}

fn pointer(properties: &Option<Properties>) -> *const SofelHintProperties {
    properties.as_ref().map_or(std::ptr::null(), |value| {
        (value as *const Properties).cast::<SofelHintProperties>()
    })
}

/// The native configurations: FreeType's defaults, given and as NULL, and
/// stem darkening of each PostScript module.
fn native_configurations() -> Vec<Configuration> {
    let mut darkened = HintProperties::default();
    darkened.cff.no_stem_darkening = false;
    darkened.type1.no_stem_darkening = false;
    darkened.t1cid.no_stem_darkening = false;
    let mut flat = darkened;
    for module in [&mut flat.cff, &mut flat.type1, &mut flat.t1cid] {
        module.darkening_parameters = [500, 400, 500, 300, 500, 200, 500, 0];
    }
    vec![
        Configuration {
            name: "default",
            rust: HintProperties::default(),
            null: false,
        },
        Configuration {
            name: "null",
            rust: HintProperties::default(),
            null: true,
        },
        Configuration {
            name: "darkening",
            rust: darkened,
            null: false,
        },
        Configuration {
            name: "darkening-same-x",
            rust: flat,
            null: false,
        },
    ]
}

/// The automatic hinter configurations: FreeType's defaults, given and as
/// NULL, stem darkening, x-height increase and another fallback script.
fn auto_configurations() -> Vec<Configuration> {
    let mut darkened = HintProperties::default();
    darkened.autofitter.no_stem_darkening = false;
    let fallback = (0..64)
        .find(|&script| {
            AutoHintCache::default_style_for_script(script).is_some_and(|style| style != 86)
        })
        .expect("a fallback script other than the default");
    vec![
        Configuration {
            name: "default",
            rust: HintProperties::default(),
            null: false,
        },
        Configuration {
            name: "null",
            rust: HintProperties::default(),
            null: true,
        },
        Configuration {
            name: "darkening",
            rust: darkened,
            null: false,
        },
        Configuration {
            name: "x-height",
            rust: HintProperties {
                increase_x_height: 10,
                ..HintProperties::default()
            },
            null: false,
        },
        Configuration {
            name: "fallback-script",
            rust: HintProperties {
                fallback_script: Some(fallback),
                ..HintProperties::default()
            },
            null: false,
        },
    ]
}

fn testdata() -> PathBuf {
    std::env::var_os("SOFEL_TESTDATA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"),
        PathBuf::from,
    )
}

/// A Type 1 triangle with blue zones and standard stems, as in
/// `sofel-conformance`'s `legacy_autohint`, and cmr10 when the test data
/// has it.
fn type1_inputs() -> Vec<(String, Vec<u8>)> {
    let (pfa, _) = triangle::with_glyph_program_and_blues_private(
        &[
            139, 248, 136, 13, 239, 189, 1, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 139, 5, 9,
            14,
        ],
        "[100 120]",
        "/StdHW [20] def\n/StdVW [160] def\n",
    );
    let mut inputs = vec![("triangle.pfa".to_string(), pfa)];
    let cmr10 = testdata().join("extra-fonts/fonts/cmr10.pfb");
    match std::fs::read(&cmr10) {
        Ok(bytes) => inputs.push(("cmr10.pfb".to_string(), bytes)),
        Err(_) => assert!(
            std::env::var_os("SOFEL_REQUIRE_EXTRA_FONTS").is_none(),
            "{} is missing",
            cmr10.display()
        ),
    }
    inputs
}

/// The synthetic CID-keyed Type 1 face of root ADR 0100 A1.
fn cid() -> Vec<u8> {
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
    cid
}

/// The synthetic CEF wrapper of root ADR 0100 A1 around [`BARE_CFF`].
fn cef() -> Vec<u8> {
    let mut cef =
        b"OTTO\x00\x02\x00\x20\x00\x01\x00\x00CFF \x00\x00\x00\x00\x00\x00\x00\x2c".to_vec();
    cef.extend_from_slice(&u32::try_from(BARE_CFF.len()).unwrap().to_be_bytes());
    cef.extend_from_slice(b"cmap\x00\x00\x00\x00\x00\x00\x00\x54\x00\x00\x00\x18");
    cef.extend_from_slice(BARE_CFF);
    cef.resize(84, 0);
    cef.extend_from_slice(&[
        0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12, 0, 6, 0, 12, 0, 0, 0, 65, 0, 1, 0, 1,
    ]);
    cef
}

/// The synthetic Type 42 wrapper of root ADR 0100 A1, when the test data
/// has its TrueType font.
fn type42() -> Option<Vec<u8>> {
    let path = testdata().join("extra-fonts/fonts/color-svg.ttf");
    let Ok(inner) = std::fs::read(&path) else {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "{} is missing",
            path.display()
        );
        return None;
    };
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
    Some(type42)
}

/// The inputs of the native loads: Type 1, CID, bare CFF and CEF.
fn native_inputs() -> Vec<(String, Vec<u8>)> {
    let mut inputs = type1_inputs();
    inputs.push(("synthetic.cid".to_string(), cid()));
    inputs.push(("synthetic.cff".to_string(), BARE_CFF.to_vec()));
    inputs.push(("synthetic-cef.otf".to_string(), cef()));
    inputs
}

/// The inputs of the automatic hinter: the native inputs, Type 42 and PFR.
fn auto_inputs() -> Vec<(String, Vec<u8>)> {
    let mut inputs = native_inputs();
    if let Some(bytes) = type42() {
        inputs.push(("synthetic.t42".to_string(), bytes));
    }
    inputs.push(("triangle.pfr".to_string(), pfr_fixture::triangle()));
    inputs.push(("kerning.pfr".to_string(), pfr_fixture::with_kerning()));
    inputs.push(("bitmap.pfr".to_string(), pfr_fixture::bitmap_only()));
    inputs
}

/// A slot: the status or the advance, control box and overlap flag, then
/// the tags, the contour ends and the decomposition.
#[derive(Debug, PartialEq)]
struct Slot {
    result: Result<(i32, [i32; 4], u32), i32>,
    tags: Vec<u8>,
    ends: Vec<usize>,
    commands: Vec<Command>,
}

extern "C" fn move_to(user: *mut c_void, x: i32, y: i32) {
    // SAFETY: `user` is the command vector of `c_slot`.
    unsafe { &mut *user.cast::<Vec<Command>>() }.push(Command::MoveTo(Point { x, y }));
}

extern "C" fn line_to(user: *mut c_void, x: i32, y: i32) {
    // SAFETY: `user` is the command vector of `c_slot`.
    unsafe { &mut *user.cast::<Vec<Command>>() }.push(Command::LineTo(Point { x, y }));
}

extern "C" fn quad_to(user: *mut c_void, cx: i32, cy: i32, x: i32, y: i32) {
    // SAFETY: `user` is the command vector of `c_slot`.
    unsafe { &mut *user.cast::<Vec<Command>>() }
        .push(Command::QuadTo(Point { x: cx, y: cy }, Point { x, y }));
}

extern "C" fn cubic_to(user: *mut c_void, ax: i32, ay: i32, bx: i32, by: i32, x: i32, y: i32) {
    // SAFETY: `user` is the command vector of `c_slot`.
    unsafe { &mut *user.cast::<Vec<Command>>() }.push(Command::CubicTo(
        Point { x: ax, y: ay },
        Point { x: bx, y: by },
        Point { x, y },
    ));
}

extern "C" fn close(user: *mut c_void) {
    // SAFETY: `user` is the command vector of `c_slot`.
    unsafe { &mut *user.cast::<Vec<Command>>() }.push(Command::Close);
}

/// The slot of a C load: the status and outputs, then what the scratch
/// holds after a successful load.
fn c_slot(
    load: impl FnOnce(&mut [i32; 4], &mut u32, &mut i32) -> i32,
    scratch: *mut SofelOutlineScratch,
) -> Slot {
    let (mut cbox, mut overlap, mut advance) = ([7; 4], 7, 7);
    let status = load(&mut cbox, &mut overlap, &mut advance);
    if status != 0 {
        assert_eq!((cbox, overlap, advance), ([7; 4], 7, 7), "outputs written");
        return Slot {
            result: Err(status),
            tags: Vec::new(),
            ends: Vec::new(),
            commands: Vec::new(),
        };
    }
    let (mut tags, mut num_points, mut ends, mut num_contours) =
        (std::ptr::null(), 0, std::ptr::null(), 0);
    // SAFETY: scratch is live and the outputs are writable.
    let listed = unsafe {
        sofel_outline_tags_and_contours(
            scratch,
            &mut tags,
            &mut num_points,
            &mut ends,
            &mut num_contours,
        )
    };
    assert_eq!(listed, 0);
    let mut commands = Vec::<Command>::new();
    // SAFETY: scratch is live; the callbacks write to `commands`.
    let decomposed = unsafe {
        sofel_outline_decompose(
            scratch,
            0,
            0,
            1,
            Some(move_to),
            Some(line_to),
            Some(quad_to),
            Some(cubic_to),
            Some(close),
            (&mut commands as *mut Vec<Command>).cast(),
        )
    };
    assert_eq!(decomposed, 0);
    // SAFETY: the arrays stay valid until the scratch changes.
    let (tags, ends) = unsafe {
        (
            std::slice::from_raw_parts(tags, num_points).to_vec(),
            std::slice::from_raw_parts(ends, num_contours).to_vec(),
        )
    };
    Slot {
        result: Ok((advance, cbox, overlap)),
        tags,
        ends,
        commands,
    }
}

fn error_code(error: OutlineError) -> i32 {
    match error {
        OutlineError::InvalidGlyphIndex => -6,
        OutlineError::NoGlyphData | OutlineError::UnsupportedFormat => -7,
        OutlineError::InvalidOutline | OutlineError::InvalidCharString => -8,
        OutlineError::InvalidComposite => -9,
        OutlineError::InvalidCff => -13,
        OutlineError::AutoHintUnsupported => -18,
        OutlineError::InvalidHintProperties => -12,
    }
}

/// The slot of a Rust load into `scratch`.
fn rust_slot(
    loaded: Result<(sofel_outline::OutlineInfo, i32), OutlineError>,
    scratch: &Scratch,
) -> Slot {
    match loaded {
        Ok((info, advance)) => {
            let mut commands = Vec::new();
            scratch
                .decompose(Point::default(), 1, &mut FnPen(|c| commands.push(c)))
                .unwrap();
            let c = info.cbox;
            Slot {
                result: Ok((
                    advance,
                    [c.x_min, c.y_min, c.x_max, c.y_max],
                    u32::from(info.overlap),
                )),
                tags: scratch.point_tags().to_vec(),
                ends: scratch.contour_ends().to_vec(),
                commands,
            }
        }
        Err(error) => Slot {
            result: Err(error_code(error)),
            tags: Vec::new(),
            ends: Vec::new(),
            commands: Vec::new(),
        },
    }
}

/// The points, tags and contour ends of FreeType's PostScript slot for a
/// pen's commands: each segment adds its points, and a contour's last
/// point is dropped when it repeats the first (`t1_builder_close_contour`).
fn postscript_slot(commands: &[Command]) -> (Vec<Point>, Vec<u8>, Vec<usize>) {
    let (mut points, mut tags, mut ends) = (Vec::new(), Vec::new(), Vec::new());
    let mut start = 0;
    for &command in commands {
        match command {
            Command::MoveTo(p) => {
                start = points.len();
                points.push(p);
                tags.push(1);
            }
            Command::LineTo(p) => {
                points.push(p);
                tags.push(1);
            }
            Command::QuadTo(c, p) => {
                points.extend([c, p]);
                tags.extend([0, 1]);
            }
            Command::CubicTo(a, b, p) => {
                points.extend([a, b, p]);
                tags.extend([2, 2, 1]);
            }
            Command::Close => {
                if points.len() > start + 1 && points.last() == points.get(start) {
                    points.pop();
                    tags.pop();
                }
                if let Some(end) = points.len().checked_sub(1)
                    && end >= start
                {
                    ends.push(end);
                }
            }
        }
    }
    (points, tags, ends)
}

/// The points of a cubic and line outline from its decomposition: every
/// segment's points, without the end point of the segment that closes
/// each contour.
fn decomposed_points(commands: &[Command]) -> Vec<Point> {
    let mut points = Vec::new();
    for (index, &command) in commands.iter().enumerate() {
        let closing = matches!(commands.get(index + 1), Some(Command::Close));
        match command {
            Command::MoveTo(p) => points.push(p),
            Command::LineTo(p) => {
                if !closing {
                    points.push(p);
                }
            }
            Command::QuadTo(c, p) => {
                points.push(c);
                if !closing {
                    points.push(p);
                }
            }
            Command::CubicTo(a, b, p) => {
                points.extend([a, b]);
                if !closing {
                    points.push(p);
                }
            }
            Command::Close => {}
        }
    }
    points
}

/// The slot of a Type 1 or CID native load in Rust: the pen's commands as
/// FreeType's slot, compared by points instead of decomposition.
fn rust_postscript_slot(
    drawn: impl FnOnce(&mut Vec<Command>) -> Result<(sofel_outline::OutlineInfo, i32), OutlineError>,
) -> (Slot, Vec<Point>) {
    let mut commands = Vec::new();
    match drawn(&mut commands) {
        Ok((info, advance)) => {
            let (points, tags, ends) = postscript_slot(&commands);
            let c = info.cbox;
            (
                Slot {
                    result: Ok((
                        advance,
                        [c.x_min, c.y_min, c.x_max, c.y_max],
                        u32::from(info.overlap),
                    )),
                    tags,
                    ends,
                    commands: Vec::new(),
                },
                points,
            )
        }
        Err(error) => (
            Slot {
                result: Err(error_code(error)),
                tags: Vec::new(),
                ends: Vec::new(),
                commands: Vec::new(),
            },
            Vec::new(),
        ),
    }
}

fn open_c(bytes: &[u8], index: u32) -> *mut SofelFace {
    let mut error = 1;
    // SAFETY: bytes is live for the call; the face copies it.
    let face = unsafe { sofel_face_create(bytes.as_ptr(), bytes.len(), index, &mut error) };
    assert_eq!(error, 0);
    assert!(!face.is_null());
    face
}

/// The C native load of one glyph and the Rust load of the same glyph.
fn native_pair(
    face: Face<'_>,
    c_face: *const SofelFace,
    glyph: u32,
    ppem: u16,
    target: (u32, HintTarget),
    configuration: &Configuration,
    c_scratch: *mut SofelOutlineScratch,
) -> (Slot, Slot) {
    let properties = configuration.c();
    let mut actual = c_slot(
        |cbox, overlap, advance| {
            // SAFETY: the handles are live and the outputs writable.
            unsafe {
                sofel_face_outline_load_native(
                    c_face,
                    glyph,
                    ppem,
                    target.0,
                    pointer(&properties),
                    c_scratch,
                    cbox.as_mut_ptr(),
                    overlap,
                    advance,
                )
            }
        },
        c_scratch,
    );
    let rust = &configuration.rust;
    let scale = |units: i32| {
        let factor = Fixed(div_fix(i32::from(ppem) * 64, units));
        Scale::Scaled {
            x: factor,
            y: factor,
        }
    };
    let index = usize::try_from(glyph).unwrap();
    let expected = match face {
        Face::Type1(font) => {
            let (slot, points) = rust_postscript_slot(|commands| {
                draw_type1_native_with_properties(
                    font,
                    index,
                    scale(i32::from(font.units_per_em())),
                    target.1,
                    rust,
                    &mut FnPen(|c| commands.push(c)),
                )
            });
            assert_eq!(decomposed_points(&actual.commands), points);
            actual.commands.clear();
            slot
        }
        Face::Cid(font) => {
            let (slot, points) = rust_postscript_slot(|commands| {
                draw_cid_native_with_properties(
                    font,
                    index,
                    scale(i32::from(font.units_per_em())),
                    target.1,
                    rust,
                    &mut FnPen(|c| commands.push(c)),
                )
            });
            assert_eq!(decomposed_points(&actual.commands), points);
            actual.commands.clear();
            slot
        }
        Face::BareCff(font) => {
            let mut scratch = Scratch::default();
            let loaded = load_bare_cff_hinted(font, GlyphId(glyph), ppem, rust, &mut scratch);
            rust_slot(loaded, &scratch)
        }
        _ => panic!("not a native face"),
    };
    (actual, expected)
}

#[test]
fn adr0110_i1_native_loads_match_rust() {
    let c_scratch = sofel_outline_scratch_create();
    let mut compared = 0;
    for (name, bytes) in native_inputs() {
        let data = FaceData::new(&bytes).unwrap();
        let opened = data.open(0).unwrap();
        let face = opened.as_face();
        let c_face = open_c(&bytes, 0);
        for configuration in native_configurations() {
            for glyph in 0..face.glyph_count() {
                for ppem in PPEMS {
                    for target in TARGETS {
                        let (actual, expected) = native_pair(
                            face,
                            c_face,
                            glyph,
                            ppem,
                            target,
                            &configuration,
                            c_scratch,
                        );
                        assert_eq!(
                            actual, expected,
                            "{name} {} glyph {glyph} ppem {ppem} target {}",
                            configuration.name, target.0
                        );
                        assert!(expected.result.is_ok(), "{name} glyph {glyph} failed");
                        compared += 1;
                    }
                }
            }
        }
        // SAFETY: created above and destroyed once.
        unsafe { sofel_face_destroy(c_face) };
    }
    // SAFETY: created above and destroyed once.
    unsafe { sofel_outline_scratch_destroy(c_scratch) };
    assert!(compared > 0);
}

/// The C automatic hinter load of one glyph with a C cache, and the Rust
/// load with a Rust cache made from the same properties.
#[allow(clippy::too_many_arguments)]
fn auto_pair(
    face: Face<'_>,
    c_face: *const SofelFace,
    c_cache: *mut SofelAutoHintCache,
    cache: &mut AutoHintCache,
    glyph: u32,
    ppem: u16,
    target: (u32, HintTarget),
    configuration: &Configuration,
    c_scratch: *mut SofelOutlineScratch,
) -> (Slot, Slot) {
    let properties = configuration.c();
    let actual = c_slot(
        |cbox, overlap, advance| {
            // SAFETY: the handles are live and the outputs writable.
            unsafe {
                sofel_face_outline_load_auto_hinted(
                    c_face,
                    glyph,
                    ppem,
                    target.0,
                    c_cache,
                    pointer(&properties),
                    c_scratch,
                    cbox.as_mut_ptr(),
                    overlap,
                    advance,
                )
            }
        },
        c_scratch,
    );
    let mut scratch = Scratch::default();
    let loaded = load_face_auto_hinted(
        face,
        GlyphId(glyph),
        ppem,
        target.1,
        cache,
        &configuration.rust,
        &mut scratch,
    );
    (actual, rust_slot(loaded, &scratch))
}

#[test]
fn adr0110_i2_auto_hinted_loads_match_rust() {
    let c_scratch = sofel_outline_scratch_create();
    let mut compared = 0;
    for (name, bytes) in auto_inputs() {
        let data = FaceData::new(&bytes).unwrap();
        for index in 0..data.face_count().unwrap() {
            let opened = data.open(index).unwrap();
            let face = opened.as_face();
            let c_face = open_c(&bytes, index);
            for configuration in auto_configurations() {
                // The cache is made with the default properties and loaded
                // with the configuration's, so a fallback script that
                // differs rebuilds the style coverage for the load.
                let defaults = HintProperties::default();
                let mut cache = AutoHintCache::for_face(face, &defaults).unwrap();
                // SAFETY: c_face is live; NULL selects the defaults.
                let c_cache = unsafe { sofel_face_autohint_cache_create(c_face, std::ptr::null()) };
                assert!(!c_cache.is_null(), "{name}");
                for glyph in 0..face.glyph_count() {
                    for ppem in PPEMS {
                        for target in TARGETS {
                            let (actual, expected) = auto_pair(
                                face,
                                c_face,
                                c_cache,
                                &mut cache,
                                glyph,
                                ppem,
                                target,
                                &configuration,
                                c_scratch,
                            );
                            assert_eq!(
                                actual, expected,
                                "{name} {} glyph {glyph} ppem {ppem} target {}",
                                configuration.name, target.0
                            );
                            compared += 1;
                        }
                    }
                }
                // SAFETY: created above and destroyed once.
                unsafe { sofel_autohint_cache_destroy(c_cache) };
            }
            // SAFETY: created above and destroyed once.
            unsafe { sofel_face_destroy(c_face) };
        }
    }
    // SAFETY: created above and destroyed once.
    unsafe { sofel_outline_scratch_destroy(c_scratch) };
    assert!(compared > 0);
}

#[test]
fn adr0110_i2_cache_made_with_properties_matches_rust() {
    let c_scratch = sofel_outline_scratch_create();
    for (name, bytes) in auto_inputs() {
        let data = FaceData::new(&bytes).unwrap();
        let opened = data.open(0).unwrap();
        let face = opened.as_face();
        let c_face = open_c(&bytes, 0);
        for configuration in auto_configurations() {
            let properties = configuration.c();
            let mut cache = AutoHintCache::for_face(face, &configuration.rust).unwrap();
            // SAFETY: c_face is live and the properties readable or NULL.
            let c_cache = unsafe { sofel_face_autohint_cache_create(c_face, pointer(&properties)) };
            assert!(!c_cache.is_null(), "{name} {}", configuration.name);
            for glyph in 0..face.glyph_count() {
                let mut style = 0;
                // SAFETY: c_cache is live and style writable.
                let status =
                    unsafe { sofel_autohint_cache_glyph_style(c_cache, glyph, &mut style) };
                assert_eq!(status, 0);
                assert_eq!(Some(style), cache.glyph_style(GlyphId(glyph)));
                let (actual, expected) = auto_pair(
                    face,
                    c_face,
                    c_cache,
                    &mut cache,
                    glyph,
                    12,
                    TARGETS[1],
                    &configuration,
                    c_scratch,
                );
                assert_eq!(
                    actual, expected,
                    "{name} {} glyph {glyph}",
                    configuration.name
                );
            }
            // SAFETY: created above and destroyed once.
            unsafe { sofel_autohint_cache_destroy(c_cache) };
        }
        // SAFETY: created above and destroyed once.
        unsafe { sofel_face_destroy(c_face) };
    }
    // SAFETY: created above and destroyed once.
    unsafe { sofel_outline_scratch_destroy(c_scratch) };
}

#[test]
fn adr0110_i3_unsupported_faces_write_nothing() {
    let sfnt = build::sfnt(&build::sample_tables_with_glyf());
    let bdf = include_bytes!("../../sofel-bitmapfont/tests/data/mono.bdf");
    let pfr = pfr_fixture::triangle();
    let c_scratch = sofel_outline_scratch_create();
    let pfr_face = open_c(&pfr, 0);
    let bdf_face = open_c(bdf, 0);
    for face in [pfr_face, bdf_face] {
        let slot = c_slot(
            |cbox, overlap, advance| {
                // SAFETY: the handles are live and the outputs writable.
                unsafe {
                    sofel_face_outline_load_native(
                        face,
                        0,
                        12,
                        0,
                        std::ptr::null(),
                        c_scratch,
                        cbox.as_mut_ptr(),
                        overlap,
                        advance,
                    )
                }
            },
            c_scratch,
        );
        assert_eq!(slot.result, Err(-18));
    }
    let sfnt_face = open_c(&sfnt, 0);
    for face in [sfnt_face, bdf_face] {
        // SAFETY: face is live; NULL selects the defaults.
        assert!(unsafe { sofel_face_autohint_cache_create(face, std::ptr::null()) }.is_null());
    }
    // An sfnt cache serves a load that the sfnt face must refuse.
    let mut error = 1;
    // SAFETY: sfnt is live for the call; the font borrows it until destroyed below.
    let font = unsafe { sofel_font_create(sfnt.as_ptr(), sfnt.len(), 0, &mut error) };
    assert_eq!(error, 0);
    // SAFETY: font is live; NULL selects the default location.
    let cache = unsafe { sofel_autohint_cache_create(font, std::ptr::null()) };
    assert!(!cache.is_null());
    for face in [sfnt_face, bdf_face] {
        let slot = c_slot(
            |cbox, overlap, advance| {
                // SAFETY: the handles are live and the outputs writable.
                unsafe {
                    sofel_face_outline_load_auto_hinted(
                        face,
                        0,
                        12,
                        0,
                        cache,
                        std::ptr::null(),
                        c_scratch,
                        cbox.as_mut_ptr(),
                        overlap,
                        advance,
                    )
                }
            },
            c_scratch,
        );
        assert_eq!(slot.result, Err(-18));
    }
    // SAFETY: the handles were created above and are destroyed once.
    unsafe {
        sofel_autohint_cache_destroy(cache);
        sofel_font_destroy(font);
        sofel_face_destroy(sfnt_face);
        sofel_face_destroy(pfr_face);
        sofel_face_destroy(bdf_face);
        sofel_outline_scratch_destroy(c_scratch);
    }
}

#[test]
fn adr0110_i4_invalid_properties_write_nothing() {
    let c_scratch = sofel_outline_scratch_create();
    let mut invalid = Properties::from(&HintProperties::default());
    invalid.type1.darkening_parameters = [0, 501, 0, 0, 0, 0, 0, 0];
    invalid.cff.darkening_parameters = [0, 501, 0, 0, 0, 0, 0, 0];
    invalid.autofitter.darkening_parameters = [0, 501, 0, 0, 0, 0, 0, 0];
    let invalid = Some(invalid);
    for (_, bytes) in native_inputs() {
        let face = open_c(&bytes, 0);
        // SAFETY: face is live; the properties are readable.
        assert!(unsafe { sofel_face_autohint_cache_create(face, pointer(&invalid)) }.is_null());
        // SAFETY: face is live; NULL selects the defaults.
        let cache = unsafe { sofel_face_autohint_cache_create(face, std::ptr::null()) };
        assert!(!cache.is_null());
        let native = c_slot(
            |cbox, overlap, advance| {
                // SAFETY: the handles are live and the outputs writable.
                unsafe {
                    sofel_face_outline_load_native(
                        face,
                        0,
                        12,
                        0,
                        pointer(&invalid),
                        c_scratch,
                        cbox.as_mut_ptr(),
                        overlap,
                        advance,
                    )
                }
            },
            c_scratch,
        );
        assert_eq!(native.result, Err(-12));
        let auto = c_slot(
            |cbox, overlap, advance| {
                // SAFETY: the handles are live and the outputs writable.
                unsafe {
                    sofel_face_outline_load_auto_hinted(
                        face,
                        0,
                        12,
                        0,
                        cache,
                        pointer(&invalid),
                        c_scratch,
                        cbox.as_mut_ptr(),
                        overlap,
                        advance,
                    )
                }
            },
            c_scratch,
        );
        assert_eq!(auto.result, Err(-12));
        // SAFETY: created above and destroyed once.
        unsafe {
            sofel_autohint_cache_destroy(cache);
            sofel_face_destroy(face);
        }
    }
    // SAFETY: created above and destroyed once.
    unsafe { sofel_outline_scratch_destroy(c_scratch) };
}

/// A module's name, a face it loads and the setting of that module.
type Case = (&'static str, Vec<u8>, fn(&mut HintProperties));

/// ADR 0086's `:57`: each module's stem darkening given through the C
/// properties reaches the load, as the same Rust properties do, and
/// changes the result of at least one load of each module.
#[test]
fn adr0110_a1_module_properties_reach_the_loads_from_c() {
    let c_scratch = sofel_outline_scratch_create();
    let (pfa, _) = triangle::with_glyph_program_and_blues_private(
        &[
            139, 248, 136, 13, 239, 189, 1, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 139, 5, 9,
            14,
        ],
        "[100 120]",
        "/StdHW [20] def\n/StdVW [160] def\n",
    );
    let cases: [Case; 4] = [
        ("type1", pfa, |p| p.type1.no_stem_darkening = false),
        ("t1cid", cid(), |p| p.t1cid.no_stem_darkening = false),
        ("cff", BARE_CFF.to_vec(), |p| {
            p.cff.no_stem_darkening = false
        }),
        ("autofitter", pfr_fixture::triangle(), |p| {
            p.autofitter.no_stem_darkening = false;
        }),
    ];
    for (module, bytes, set) in cases {
        let data = FaceData::new(&bytes).unwrap();
        let opened = data.open(0).unwrap();
        let face = opened.as_face();
        let c_face = open_c(&bytes, 0);
        let mut rust = HintProperties::default();
        set(&mut rust);
        let configured = Configuration {
            name: module,
            rust,
            null: false,
        };
        let plain = Configuration {
            name: "default",
            rust: HintProperties::default(),
            null: true,
        };
        let mut changed = false;
        for glyph in 0..face.glyph_count() {
            for (ppem, target) in PPEMS.flat_map(|ppem| TARGETS.map(|target| (ppem, target))) {
                let pair = |configuration: &Configuration| {
                    if module == "autofitter" {
                        let mut cache = AutoHintCache::for_face(face, &configuration.rust).unwrap();
                        let properties = configuration.c();
                        // SAFETY: c_face is live and the properties readable or NULL.
                        let c_cache = unsafe {
                            sofel_face_autohint_cache_create(c_face, pointer(&properties))
                        };
                        let pair = auto_pair(
                            face,
                            c_face,
                            c_cache,
                            &mut cache,
                            glyph,
                            ppem,
                            target,
                            configuration,
                            c_scratch,
                        );
                        // SAFETY: created above and destroyed once.
                        unsafe { sofel_autohint_cache_destroy(c_cache) };
                        pair
                    } else {
                        native_pair(face, c_face, glyph, ppem, target, configuration, c_scratch)
                    }
                };
                let (actual, expected) = pair(&configured);
                assert_eq!(
                    actual, expected,
                    "{module} glyph {glyph} ppem {ppem} target {}",
                    target.0
                );
                let (default, _) = pair(&plain);
                changed |= actual != default;
            }
        }
        assert!(changed, "{module}: stem darkening changed no load");
        // SAFETY: created above and destroyed once.
        unsafe { sofel_face_destroy(c_face) };
    }
    // SAFETY: created above and destroyed once.
    unsafe { sofel_outline_scratch_destroy(c_scratch) };
}
