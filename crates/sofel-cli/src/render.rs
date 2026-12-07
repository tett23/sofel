//! `sofel-render`: render one glyph to a PGM image (ADR 0012).

use std::ffi::OsString;
use std::io::Write;

use sofel_font::read::GlyphId;
use sofel_font::{BareCffFace, BitmapFormat, Face, Font, Type1Face, Type1Source};
use sofel_outline::{AutoHintCache, HintMode, HintProperties, HintTarget, Outlines, Scratch};
use sofel_raster::Rasterizer;
use sofel_type1::cid::CidFace;

use sofel_glyph_render as glyph;

/// The usage text, printed for `--help` and after a usage error.
pub const HELP: &str = "\
usage: sofel-render [--face N] --ppem P [--no-bitmap] [--color [--palette N]]
                    (--glyph G | --char U+XXXX) FILE

Renders one glyph without hinting, as FreeType's FT_Render_Glyph with
FT_RENDER_MODE_NORMAL does, and writes a PGM image (P5, 8-bit gray,
black ink on white) to standard output. The bitmap position is in a
comment line: `# left <x> top <y>`.

When the font has a bitmap strike of P pixels per em and the glyph has a
bitmap in it, the bitmap is written instead, as FreeType loads it
(ADR 0023): 1, 2, 4 and 8-bit bitmaps as PGM, 32-bit ones as PAM (P7,
TUPLTYPE RGB_ALPHA, not premultiplied).

With --color, COLR version 0 layers are drawn in color as FreeType's
FT_LOAD_COLOR does (ADR 0023). OT-SVG rect and circle gradients are
drawn in color (ADR 0072). The image is written as PAM; the color of
palette entry 0xFFFF is white when the palette is marked for dark
backgrounds, else black.

BDF and PCF bitmap faces use their single fixed strike. PCF supports
monochrome glyphs; both formats write PGM (ADR 0065).

PFR faces use an embedded monochrome strike at the requested size when
available, and otherwise render the unhinted outline as PGM (ADR 0065).

Bare CFF 1 and CEF faces use their PostScript character mapping and unhinted
outlines for --char and --glyph. `sofel render --text` also shapes bare
CFF characters through its font callbacks (ADR 0065).

Type 1 PFA and PFB faces render their unhinted outlines by glyph index,
glyph-name Unicode character, or shaped text (ADR 0065).

  --variations LIST   design coordinates, e.g. wght=500
  --named-instance N  start at named instance N (zero-based)
  --face N      the font in a collection (default 0)
  --ppem P      the size in pixels per em
  --hint auto|native   use the selected hinter for an outline glyph
  --hint-property MODULE:NAME=VALUE
                set a hinting module property for this load
  --no-bitmap   draw the outline even when there is a bitmap
                (FT_LOAD_NO_BITMAP)
  --color       draw supported color glyphs in color
  --palette N   the CPAL palette for --color (default 0)
  --glyph G     the glyph id
  --char U+XXXX the character, mapped through the font's cmap

Exit status:
  0  the image was written
  1  the font, character or glyph cannot be rendered, or the glyph is
     empty
  2  wrong usage
";

struct Args {
    location: crate::variation_options::LocationOptions,
    face: u32,
    ppem: u16,
    no_bitmap: bool,
    color: bool,
    palette: u16,
    palette_given: bool,
    hint: Option<HintMode>,
    hint_properties: HintProperties,
    target: Target,
    features: Vec<sofel_shape::Feature>,
    file: OsString,
}

enum Target {
    Glyph(u32),
    Char(u32),
    Text(String),
    TextFile(OsString),
}

fn parse(args: &[OsString], unified: bool) -> Result<Option<Args>, String> {
    let (mut face, mut ppem, mut target, mut file) = (0u32, None, None, None);
    let mut location = crate::variation_options::LocationOptions::default();
    let mut no_bitmap = false;
    let mut hint = None;
    let mut hint_property_given = false;
    let mut hint_properties = HintProperties::default();
    let mut features = Vec::new();
    let (mut color, mut palette, mut palette_given) = (false, 0u16, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .and_then(|v| v.to_str())
                .map(str::to_string)
                .ok_or_else(|| format!("{name} needs a value"))
        };
        if location.consume(a.to_str(), &mut value)? {
            continue;
        }
        let (name, inline) = a
            .to_str()
            .map(|s| s.split_once('=').map_or((s, None), |(k, v)| (k, Some(v))))
            .unwrap_or(("", None));
        if unified && matches!(name, "--text" | "--text-file" | "--features") {
            let raw = match inline {
                Some(s) => OsString::from(s),
                None => it
                    .next()
                    .cloned()
                    .ok_or_else(|| format!("{name} needs a value"))?,
            };
            if name == "--features" {
                let s = raw.to_str().ok_or("--features requires UTF-8")?;
                features = crate::shape::parse_feature_list(s.as_bytes());
                continue;
            }
            if target.is_some() {
                return Err("give one of --text, --text-file, --glyph and --char".into());
            }
            target = Some(if name == "--text" {
                Target::Text(raw.into_string().map_err(|_| "--text requires UTF-8")?)
            } else {
                Target::TextFile(raw)
            });
            continue;
        }
        match a.to_str() {
            Some("--help" | "-h") => return Ok(None),
            Some("--face") => face = value("--face")?.parse().map_err(|_| "bad --face")?,
            Some("--no-bitmap") => no_bitmap = true,
            Some("--hint") => {
                hint = Some(match value("--hint")?.as_str() {
                    "auto" => HintMode::Auto,
                    "native" => HintMode::NativeV40,
                    _ => return Err("--hint supports auto or native".into()),
                });
            }
            Some("--hint-property") => {
                hint_property_given = true;
                parse_hint_property(&value("--hint-property")?, &mut hint_properties)?;
            }
            Some("--color") => color = true,
            Some("--palette") => {
                palette_given = true;
                palette = value("--palette")?.parse().map_err(|_| "bad --palette")?;
            }
            Some("--ppem") => {
                let p: u16 = value("--ppem")?.parse().map_err(|_| "bad --ppem")?;
                if p == 0 {
                    return Err("--ppem must be positive".into());
                }
                ppem = Some(p);
            }
            Some(o @ ("--glyph" | "--char")) => {
                if target.is_some() {
                    return Err("give one of --glyph and --char".into());
                }
                let v = value(o)?;
                target = Some(if o == "--glyph" {
                    Target::Glyph(v.parse().map_err(|_| "bad --glyph")?)
                } else {
                    let hex = v
                        .strip_prefix("U+")
                        .or_else(|| v.strip_prefix("u+"))
                        .ok_or("bad --char")?;
                    Target::Char(u32::from_str_radix(hex, 16).map_err(|_| "bad --char")?)
                });
            }
            Some(s) if s.starts_with('-') && s.len() > 1 => {
                return Err(format!("unknown option {s}"));
            }
            _ => {
                if file.replace(a.clone()).is_some() {
                    return Err("give one file".into());
                }
            }
        }
    }
    hint_properties
        .validate()
        .map_err(|_| "bad darkening-parameters")?;
    if hint_property_given && hint.is_none() {
        return Err("--hint-property requires --hint auto or native".into());
    }
    Ok(Some(Args {
        location,
        face,
        no_bitmap,
        color,
        palette,
        palette_given,
        hint,
        hint_properties,
        ppem: ppem.ok_or("--ppem is required")?,
        target: target.ok_or("give --glyph or --char")?,
        features,
        file: file.ok_or("no file given")?,
    }))
}

pub(crate) fn parse_hint_property(
    raw: &str,
    properties: &mut HintProperties,
) -> Result<(), String> {
    let (module, rest) = raw.split_once(':').ok_or("bad --hint-property")?;
    let (name, value) = rest.split_once('=').ok_or("bad --hint-property")?;
    if module == "autofitter" {
        match name {
            "increase-x-height" => {
                properties.increase_x_height =
                    value.parse().map_err(|_| "bad increase-x-height")?;
                return Ok(());
            }
            "fallback-script" => {
                properties.fallback_script =
                    Some(value.parse().map_err(|_| "bad fallback-script")?);
                return Ok(());
            }
            "default-script" => {
                properties.default_script = Some(value.parse().map_err(|_| "bad default-script")?);
                return Ok(());
            }
            _ => {}
        }
    }
    let postscript = match module {
        "autofitter" => &mut properties.autofitter,
        "cff" => &mut properties.cff,
        "type1" => &mut properties.type1,
        "t1cid" => &mut properties.t1cid,
        _ => return Err("unknown hint module".into()),
    };
    match name {
        "no-stem-darkening" => {
            postscript.no_stem_darkening = match value {
                "1" | "true" => true,
                "0" | "false" => false,
                _ => return Err("bad no-stem-darkening".into()),
            };
        }
        "darkening-parameters" => {
            let values = value
                .split(',')
                .map(str::parse::<i32>)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| "bad darkening-parameters")?;
            postscript.darkening_parameters =
                values.try_into().map_err(|_| "bad darkening-parameters")?;
        }
        _ => return Err("unknown hint property".into()),
    }
    Ok(())
}

/// Runs the command with `args` (without the program name). Returns the
/// exit status.
pub fn run(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    run_parsed(args, out, err, false)
}

/// Runs `sofel render`, including shaped text input.
pub fn run_unified(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if has_text_input(args) {
        run_parsed(args, out, err, true)
    } else {
        run(args, out, err)
    }
}

// Identify text input without mistaking another option's value for an option.
fn has_text_input(args: &[OsString]) -> bool {
    let mut skip_value = false;
    for arg in args {
        if skip_value {
            skip_value = false;
            continue;
        }
        let Some(s) = arg.to_str() else { continue };
        let (key, inline) = s.split_once('=').map_or((s, None), |(k, v)| (k, Some(v)));
        if matches!(key, "--text" | "--text-file") {
            return true;
        }
        if inline.is_none()
            && matches!(
                key,
                "--face"
                    | "--ppem"
                    | "--palette"
                    | "--glyph"
                    | "--char"
                    | "--variations"
                    | "--named-instance"
                    | "--features"
                    | "--hint"
                    | "--hint-property"
            )
        {
            skip_value = true;
        }
    }
    false
}

fn run_parsed(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write, unified: bool) -> i32 {
    let args = match parse(args, unified) {
        Ok(Some(a)) => a,
        Ok(None) => {
            let _ = out.write_all(HELP.as_bytes());
            return 0;
        }
        Err(e) => {
            let _ = writeln!(err, "sofel-render: {e}\n\n{HELP}");
            return 2;
        }
    };
    let fail = |err: &mut dyn Write, msg: String| {
        let _ = writeln!(err, "sofel-render: {msg}");
        1
    };
    if args.hint.is_some()
        && (args.color || matches!(args.target, Target::Text(_) | Target::TextFile(_)))
    {
        let _ = writeln!(
            err,
            "sofel-render: --hint requires a monochrome outline glyph"
        );
        return 2;
    }
    if matches!(args.target, Target::Text(_) | Target::TextFile(_))
        && args.palette_given
        && !args.color
    {
        let _ = writeln!(err, "sofel render: --palette requires --color");
        return 2;
    }
    let text = match &args.target {
        Target::Text(s) => Some(s.clone()),
        Target::TextFile(path) => {
            let bytes = match std::fs::read(path) {
                Ok(b) => b,
                Err(e) => return fail(err, format!("{}: {e}", path.to_string_lossy())),
            };
            let mut s = match String::from_utf8(bytes) {
                Ok(s) => s,
                Err(_) => {
                    let _ = writeln!(err, "sofel render: text file is not UTF-8");
                    return 2;
                }
            };
            if s.ends_with("\r\n") {
                s.truncate(s.len().saturating_sub(2));
            } else if s.ends_with('\n') {
                s.pop();
            }
            Some(s)
        }
        _ => None,
    };
    if text.as_deref().is_some_and(|s| s.contains(['\r', '\n'])) {
        let _ = writeln!(err, "sofel render: text must be one line");
        return 2;
    }
    let bytes = match std::fs::read(&args.file) {
        Ok(b) => b,
        Err(e) => return fail(err, format!("{}: {e}", args.file.to_string_lossy())),
    };
    let bytes = match crate::font_input::unpack(bytes) {
        Ok(data) => data,
        Err(d) => return fail(err, format!("{} at byte {}", d.kind, d.offset)),
    };
    if let Some(format) = BitmapFormat::detect(&bytes) {
        return render_fixed(format, &bytes, &args, text.as_deref(), out, err);
    }
    if bytes.starts_with(b"PFR0") {
        return render_pfr(&bytes, &args, text.as_deref(), out, err);
    }
    if bytes.starts_with(b"%!PS-Adobe-3.0 Resource-CIDFont") {
        return render_cid(&bytes, &args, out, err);
    }
    if bytes.first() == Some(&1)
        || sofel_font::read::sfnt::Sfnt::new(&bytes)
            .is_ok_and(|sfnt| sofel_font::read::cff::is_cef(&sfnt))
    {
        return render_bare_cff(&bytes, &args, text.as_deref(), out, err);
    }
    if Type1Source::has_text_header(&bytes) || bytes.starts_with(&[0x80, 0x01]) {
        return render_type1(&bytes, &args, text.as_deref(), out, err);
    }
    let type42_source;
    let type42 = if bytes.starts_with(b"%!PS-TrueTypeFont") {
        type42_source = match sofel_type1::type42::Type42Source::parse(&bytes, bytes.len()) {
            Ok(source) => source,
            Err(e) => return fail(err, e.to_string()),
        };
        match Font::from_type42(&type42_source, args.face) {
            Ok(face) => Some(face),
            Err(e) => return fail(err, e.to_string()),
        }
    } else {
        None
    };
    let font = match type42.as_ref().map_or_else(
        || Font::new(&bytes, args.face),
        |face| Ok(face.inner_font()),
    ) {
        Ok(f) => f,
        Err(e) => return fail(err, format!("{}: {e}", args.file.to_string_lossy())),
    };
    let location = args.location.resolve(&font);
    if let Some(error) = location.ft_error() {
        return fail(err, format!("invalid variation location: {error:?}"));
    }
    if let Some(text) = text {
        if args.color {
            let options = sofel_color::PaintOptions {
                ppem: args.ppem,
                ..color_options(&font, args.palette)
            };
            let result = if let Some(face) = type42.as_ref() {
                crate::text_image::draw_type42_color(
                    face,
                    &location,
                    &options,
                    !args.no_bitmap,
                    &text,
                    &args.features,
                    out,
                )
            } else {
                crate::text_image::draw_color(
                    &font,
                    &location,
                    &options,
                    !args.no_bitmap,
                    &text,
                    &args.features,
                    out,
                )
            };
            return match result {
                Ok(()) => 0,
                Err(e) => fail(err, e),
            };
        }
        if let Some(face) = type42.as_ref() {
            return match crate::text_image::draw_common(
                Face::Type42(face),
                args.ppem,
                None,
                &text,
                &args.features,
                out,
            ) {
                Ok(()) => 0,
                Err(e) => fail(err, e),
            };
        }
        return match crate::text_image::draw(
            &font,
            &location,
            args.ppem,
            &text,
            &args.features,
            out,
        ) {
            Ok(()) => 0,
            Err(e) => fail(err, e),
        };
    }
    let common_type42 = type42.as_ref().map(Face::Type42);
    let public_glyph = match args.target {
        Target::Glyph(g) => GlyphId(g),
        Target::Char(c) => match common_type42
            .map_or_else(|| font.nominal_glyph(c), |face| face.nominal_glyph(c))
        {
            Some(g) => g,
            None => return fail(err, format!("no glyph for U+{c:04X}")),
        },
        Target::Text(_) | Target::TextFile(_) => unreachable!(),
    };
    let glyph = match type42.as_ref() {
        Some(face) => match face.embedded_glyph(public_glyph) {
            Some(mapped) => mapped,
            None => return fail(err, format!("invalid Type 42 glyph {}", public_glyph.0)),
        },
        None => public_glyph,
    };
    if !args.no_bitmap
        && location.ft_default()
        && let Some(image) = type42.as_ref().map_or_else(
            || bitmap_image(&font, glyph.0, args.ppem),
            |_| type42_embedded_bitmap_image(&font, glyph, args.ppem),
        )
    {
        if out.write_all(&image).is_err() {
            return fail(err, "cannot write the image".into());
        }
        return 0;
    }
    if let Some(common) = common_type42
        && !args.color
        && location.ft_default()
    {
        let mut scratch = Scratch::default();
        let mut raster = Rasterizer::new();
        let image = match glyph::render_face(
            common,
            public_glyph,
            args.ppem,
            None,
            &mut scratch,
            &mut raster,
        ) {
            Ok(image) => image,
            Err(e) => return fail(err, format!("glyph {}: {e:?}", public_glyph.0)),
        };
        if image.width == 0 || image.rows == 0 {
            return fail(err, format!("glyph {} is empty", public_glyph.0));
        }
        let mut encoded = format!(
            "P5\n# left {} top {}\n{} {}\n255\n",
            image.left, image.top, image.width, image.rows
        )
        .into_bytes();
        encoded.extend(image.pixels.iter().map(|v| !v));
        return if out.write_all(&encoded).is_ok() {
            0
        } else {
            fail(err, "cannot write the image".into())
        };
    }
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let outlines = Outlines::new(font.instance(&location));
    let rendered: Result<glyph::FaceImage, glyph::RenderError> = if args.color {
        let options = sofel_color::PaintOptions {
            ppem: args.ppem,
            ..color_options(&font, args.palette)
        };
        if args.no_bitmap
            && matches!(
                sofel_color::glyph_color_format(&font, glyph.0),
                Some(sofel_color::ColorFormat::Sbix | sofel_color::ColorFormat::Cbdt)
            )
        {
            let mut image = sofel_raster::BgraImage::default();
            match glyph::render_colr_v0(
                &outlines,
                glyph,
                args.ppem,
                &options,
                &mut scratch,
                &mut raster,
                &mut image,
            ) {
                Ok(glyph::ColorGlyph::Color) => {
                    if image.width == 0 || image.rows == 0 {
                        return fail(err, format!("glyph {} is empty", glyph.0));
                    }
                    let pam = pam_image_from_rgba(&image.to_unpremultiplied_rgba());
                    if out.write_all(&pam).is_err() {
                        return fail(err, "cannot write the image".into());
                    }
                    return 0;
                }
                Ok(glyph::ColorGlyph::Gray(b)) => Ok(glyph::FaceImage::from(b)),
                Err(e) => Err(e),
            }
        } else {
            match glyph::render_glyph_color(
                &outlines,
                glyph,
                args.ppem,
                &options,
                !args.no_bitmap,
                &mut scratch,
                &mut raster,
            ) {
                Ok(glyph::RenderedImage::Rgba(rgba)) => {
                    if rgba.width == 0 || rgba.rows == 0 {
                        return fail(err, format!("glyph {} is empty", glyph.0));
                    }
                    let pam = pam_image_from_rgba(&rgba);
                    if out.write_all(&pam).is_err() {
                        return fail(err, "cannot write the image".into());
                    }
                    return 0;
                }
                Ok(glyph::RenderedImage::Gray(gray)) => Ok(gray),
                Err(e) => Err(e),
            }
        }
    } else {
        match args.hint {
            Some(HintMode::Auto) => {
                let mut cache = AutoHintCache::new(&outlines);
                glyph::render_auto_hinted(
                    &outlines,
                    glyph,
                    args.ppem,
                    &mut cache,
                    &args.hint_properties,
                    &mut scratch,
                    &mut raster,
                )
            }
            Some(mode) => outlines
                .load_with_hint_properties(
                    glyph,
                    args.ppem,
                    mode,
                    HintTarget::Normal,
                    &mut scratch,
                    &args.hint_properties,
                )
                .map_err(glyph::RenderError::Outline)
                .and_then(|(info, _)| {
                    glyph::render_loaded(info, args.ppem, &mut scratch, &mut raster)
                }),
            None => glyph::render(&outlines, glyph, args.ppem, &mut scratch, &mut raster),
        }
        .map(glyph::FaceImage::from)
    };
    let b = match rendered {
        Ok(b) => b,
        Err(e) => return fail(err, format!("glyph {}: {e}", glyph.0)),
    };
    if b.width == 0 || b.rows == 0 {
        return fail(err, format!("glyph {} is empty", glyph.0));
    }
    let mut image = format!(
        "P5\n# left {} top {}\n{} {}\n255\n",
        b.left, b.top, b.width, b.rows
    )
    .into_bytes();
    image.extend(b.pixels.iter().map(|v| !v));
    if out.write_all(&image).is_err() {
        return fail(err, "cannot write the image".into());
    }
    0
}

fn render_type1(
    bytes: &[u8],
    args: &Args,
    text: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut fail = |message: &str| {
        let _ = writeln!(err, "sofel-render: {message}");
        1
    };
    if args.face != 0 {
        return fail("Type 1 face index out of range");
    }
    let source = if Type1Source::has_text_header(bytes) {
        Type1Source::parse_pfa(bytes, 67_108_864)
    } else {
        Type1Source::parse_pfb(bytes, 67_108_864)
    };
    let Ok(source) = source else {
        return fail("invalid Type 1 font source");
    };
    let Ok(face) = Type1Face::new(&source) else {
        return fail("invalid Type 1 face");
    };
    let common = Face::Type1(&face);
    if let Some(text) = text {
        if args.color {
            return fail("color text rendering is unavailable for Type 1 fonts");
        }
        return match crate::text_image::draw_type1(&face, args.ppem, text, &args.features, out) {
            Ok(()) => 0,
            Err(message) => fail(&message),
        };
    }
    let glyph = match args.target {
        Target::Glyph(glyph) => GlyphId(glyph),
        Target::Char(codepoint) => {
            let Some(glyph) = common.nominal_glyph(codepoint) else {
                return fail("character is not mapped");
            };
            glyph
        }
        Target::Text(_) | Target::TextFile(_) => return fail("Type 1 text input is unavailable"),
    };
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let bitmap = glyph::render_face(common, glyph, args.ppem, None, &mut scratch, &mut raster);
    let Ok(bitmap) = bitmap else {
        return fail("Type 1 glyph cannot be rendered");
    };
    if bitmap.width == 0 || bitmap.rows == 0 {
        return fail("Type 1 glyph is empty");
    }
    let mut image = format!(
        "P5\n# left {} top {}\n{} {}\n255\n",
        bitmap.left, bitmap.top, bitmap.width, bitmap.rows
    )
    .into_bytes();
    image.extend(bitmap.pixels.iter().map(|value| !value));
    if out.write_all(&image).is_err() {
        return fail("cannot write the image");
    }
    0
}

fn render_bare_cff(
    bytes: &[u8],
    args: &Args,
    text: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let fail = |err: &mut dyn Write, message: &str| {
        let _ = writeln!(err, "sofel-render: {message}");
        1
    };
    let face = match BareCffFace::new(bytes, args.face) {
        Ok(face) => face,
        Err(_) => return fail(err, "invalid bare CFF font or face"),
    };
    let common = Face::BareCff(&face);
    if let Some(text) = text {
        if args.color {
            return fail(
                err,
                "color text rendering is unavailable for bare CFF fonts",
            );
        }
        return match crate::text_image::draw_bare_cff(&face, args.ppem, text, &args.features, out) {
            Ok(()) => 0,
            Err(message) => fail(err, &message),
        };
    }
    let glyph = match args.target {
        Target::Glyph(glyph) => GlyphId(glyph),
        Target::Char(codepoint) => match common.nominal_glyph(codepoint) {
            Some(glyph) => glyph,
            None => return fail(err, "character is not mapped"),
        },
        Target::Text(_) | Target::TextFile(_) => {
            return fail(err, "bare CFF text input is unavailable");
        }
    };
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let bitmap = match glyph::render_face(common, glyph, args.ppem, None, &mut scratch, &mut raster)
    {
        Ok(bitmap) => bitmap,
        Err(_) => return fail(err, "bare CFF glyph cannot be rendered"),
    };
    if bitmap.width == 0 || bitmap.rows == 0 {
        return fail(err, "bare CFF glyph is empty");
    }
    let mut image = format!(
        "P5\n# left {} top {}\n{} {}\n255\n",
        bitmap.left, bitmap.top, bitmap.width, bitmap.rows
    )
    .into_bytes();
    image.extend(bitmap.pixels.iter().map(|value| !value));
    if out.write_all(&image).is_err() {
        return fail(err, "cannot write the image");
    }
    0
}

fn render_cid(bytes: &[u8], args: &Args, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut fail = |msg: &str| {
        let _ = writeln!(err, "sofel-render: {msg}");
        1
    };
    if args.face != 0 {
        return fail("CID face index out of range");
    }
    let Target::Glyph(glyph) = args.target else {
        return fail("CID Type 1 has no Unicode cmap; use --glyph");
    };
    let Ok(face) = CidFace::parse(bytes, 67_108_864) else {
        return fail("invalid CID Type 1 font");
    };
    let common = Face::Cid(&face);
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let Ok(b) = glyph::render_face(
        common,
        GlyphId(glyph),
        args.ppem,
        None,
        &mut scratch,
        &mut raster,
    ) else {
        return fail("CID glyph cannot be rendered");
    };
    if b.width == 0 || b.rows == 0 {
        return fail("CID glyph is empty");
    }
    let mut image = format!(
        "P5\n# left {} top {}\n{} {}\n255\n",
        b.left, b.top, b.width, b.rows
    )
    .into_bytes();
    image.extend(b.pixels.iter().map(|v| !v));
    if out.write_all(&image).is_err() {
        return fail("cannot write the image");
    }
    0
}

fn render_pfr(
    bytes: &[u8],
    args: &Args,
    text: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut fail = |message: &str| {
        let _ = writeln!(err, "sofel-render: {message}");
        1
    };
    let Ok(face) = Font::from_pfr(bytes, args.face) else {
        return fail("invalid PFR font or face");
    };
    let common = Face::Pfr(&face);
    let strike = if args.no_bitmap {
        None
    } else {
        (0..common.strike_count()).find(|&index| {
            common.strike(index).is_some_and(|(x, y)| {
                let ppem = u32::from(args.ppem);
                (x.saturating_add(32) / 64, y.saturating_add(32) / 64) == (ppem, ppem)
            })
        })
    };
    if let Some(text) = text {
        if args.color {
            return fail("color text rendering is unavailable for PFR fonts");
        }
        return match crate::text_image::draw_common(
            common,
            args.ppem,
            strike,
            text,
            &args.features,
            out,
        ) {
            Ok(()) => 0,
            Err(e) => fail(&e),
        };
    }
    let glyph = match args.target {
        Target::Glyph(glyph) => GlyphId(glyph),
        Target::Char(codepoint) => match common.nominal_glyph(codepoint) {
            Some(glyph) => glyph,
            None => return fail("character is not mapped"),
        },
        Target::Text(_) | Target::TextFile(_) => return fail("PFR text rendering is unavailable"),
    };
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let Ok(bitmap) =
        glyph::render_face(common, glyph, args.ppem, strike, &mut scratch, &mut raster)
    else {
        return fail("PFR glyph cannot be rendered");
    };
    if bitmap.width == 0 || bitmap.rows == 0 {
        return fail("PFR glyph is empty");
    }
    let mut image = format!(
        "P5\n# left {} top {}\n{} {}\n255\n",
        bitmap.left, bitmap.top, bitmap.width, bitmap.rows
    )
    .into_bytes();
    image.extend(bitmap.pixels.iter().map(|value| !value));
    if out.write_all(&image).is_err() {
        return fail("cannot write the image");
    }
    0
}

fn render_fixed(
    format: BitmapFormat,
    bytes: &[u8],
    args: &Args,
    text: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut fail = |message: &str| {
        let _ = writeln!(err, "sofel-render: {message}");
        1
    };
    let name = format.name();
    let font = match format.open(bytes, args.face) {
        Ok(font) => font,
        Err(sofel_font::FontError::IndexOutOfRange) => {
            return fail(&format!("{name} has only face 0"));
        }
        Err(_) if format == BitmapFormat::Windows => return fail("invalid FNT/FON font or face"),
        Err(_) => return fail(&format!("invalid {name} font")),
    };
    let face = Face::Bitmap(&font);
    if face.h_advance(GlyphId(0), args.ppem, Some(0)).is_err() {
        return fail(&format!("{name} has no matching bitmap strike"));
    }
    if args.no_bitmap {
        return fail(&format!("{name} has no outline"));
    }
    if let Some(text) = text {
        if args.color {
            return fail("color text rendering is unavailable for bitmap fonts");
        }
        return match crate::text_image::draw_common(
            face,
            args.ppem,
            Some(0),
            text,
            &args.features,
            out,
        ) {
            Ok(()) => 0,
            Err(e) => fail(&e),
        };
    }
    let id = match args.target {
        Target::Glyph(g) => GlyphId(g),
        Target::Char(c) => match face.nominal_glyph(c) {
            Some(g) => g,
            None => return fail("character is not mapped"),
        },
        Target::Text(_) | Target::TextFile(_) => {
            return fail(&format!("{name} text rendering is unavailable"));
        }
    };
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let image = match glyph::render_face(face, id, args.ppem, Some(0), &mut scratch, &mut raster) {
        Ok(image) => image,
        Err(_) => return fail("glyph is out of range or bitmap is invalid"),
    };
    if image.width == 0 || image.rows == 0 {
        return fail("glyph is empty");
    }
    let mut encoded = format!(
        "P5\n# left {} top {}\n{} {}\n255\n",
        image.left, image.top, image.width, image.rows
    )
    .into_bytes();
    encoded.extend(image.pixels.iter().map(|v| !v));
    if out.write_all(&encoded).is_err() {
        return fail("cannot write the image");
    }
    0
}

/// The image of `glyph`'s bitmap in the strike of `ppem` pixels per em
/// (FreeType's `FT_Match_Size`), as PGM or PAM; `None` when the font has
/// no such strike or the glyph no bitmap in it.
pub fn bitmap_image(font: &Font<'_>, glyph: u32, ppem: u16) -> Option<Vec<u8>> {
    let image = glyph::render_bitmap_strike(font, GlyphId(glyph), ppem)?;
    Some(match image {
        glyph::RenderedImage::Rgba(rgba) => pam_image_from_rgba(&rgba),
        glyph::RenderedImage::Gray(gray) => {
            let mut out = format!(
                "P5\n# left {} top {}\n{} {}\n255\n",
                gray.left, gray.top, gray.width, gray.rows
            )
            .into_bytes();
            out.extend(gray.pixels.iter().map(|v| !v));
            out
        }
    })
}

fn type42_embedded_bitmap_image(font: &Font<'_>, glyph: GlyphId, ppem: u16) -> Option<Vec<u8>> {
    let embedded = Face::Sfnt(font);
    let ppem_26_6 = u32::from(ppem) * 64;
    let strike = (0..embedded.strike_count()).find(|&index| {
        embedded
            .strike(index)
            .is_some_and(|size| size == (ppem_26_6, ppem_26_6))
    })?;
    embedded.h_advance(glyph, ppem, Some(strike)).ok()?;
    // Preserve the original bitmap encoding, including BGRA-to-PAM color output.
    bitmap_image(font, glyph.0, ppem)
}

/// The palette and foreground of `--color`: the font's palette `palette`
/// and white for entry 0xFFFF when that palette is marked for dark
/// backgrounds, else black.
fn color_options(font: &Font<'_>, palette: u16) -> sofel_color::PaintOptions<'static> {
    let dark = sofel_color::palette_flags(font, palette) & 2 != 0;
    let v = if dark { 255 } else { 0 };
    sofel_color::PaintOptions {
        palette: sofel_color::Palette::Font(palette),
        foreground: sofel_font::geom::Color::new(v, v, v, 255),
        ppem: 0,
    }
}

/// A PAM image (P7, `RGB_ALPHA`, not premultiplied) of a straight RGBA
/// image, with the position in a comment line.
fn pam_image_from_rgba(rgba: &sofel_raster::RgbaImage) -> Vec<u8> {
    let mut image = format!(
        "P7\n# left {} top {}\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
        rgba.left, rgba.top, rgba.width, rgba.rows
    )
    .into_bytes();
    image.extend_from_slice(&rgba.pixels);
    image
}
