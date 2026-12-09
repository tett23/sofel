//! Owned common-face C handles (root ADR 0100).

use sofel_font::{BdfProperty, Face, FaceData, FaceError, OpenedFace, TrackKerning, read::GlyphId};
use sofel_glyph_render::FaceRenderError;
use sofel_raster::PixelBox;

use sofel_geom::{Fixed, FnPen, div_fix};
use sofel_outline::{AutoHintCache, HintProperties, HintTarget, OutlineInfo, Scale, Scratch};

use crate::{
    BitmapOut, CPen, CloseFunc, CubicFunc, ERROR_FONT_INDEX, ERROR_INVALID_ARGUMENT,
    ERROR_INVALID_FONT, ERROR_INVALID_GLYPH, ERROR_NOT_FOUND, ERROR_NULL, ERROR_TOO_LARGE, OK,
    PointFunc, QuadFunc, SofelAutoHintCache, SofelHintProperties, SofelOutlineScratch,
    SofelRasterizer, Status, bytes, hint_target, ints, outline_error, put_info, r, raster_error,
    some, status, subset::ERROR_UNSUPPORTED, w,
};

/// `sofel_face_t`: owns its source and optional Type 1 attachment.
pub struct SofelFace {
    // Field order is the drop order: parsed views first, then attachment,
    // then the bytes and decoded source they borrow.
    opened: OpenedFace<'static>,
    _metrics: Option<Box<[u8]>>,
    data: Box<FaceData>,
    index: u32,
}

pub(crate) fn face_error(error: FaceError) -> i32 {
    match error {
        FaceError::Invalid => ERROR_INVALID_FONT,
        FaceError::IndexOutOfRange => ERROR_FONT_INDEX,
        FaceError::InvalidGlyph => ERROR_INVALID_GLYPH,
        FaceError::Overflow => ERROR_TOO_LARGE,
        FaceError::InvalidStrike | FaceError::InvalidSize | FaceError::Unsupported => {
            ERROR_INVALID_ARGUMENT
        }
    }
}

impl SofelFace {
    fn new(data: FaceData, index: u32, metrics: Option<(u32, Vec<u8>)>) -> Result<Self, i32> {
        let data = Box::new(data);
        let metrics = metrics.map(|(format, bytes)| (format, bytes.into_boxed_slice()));
        // SAFETY: `data` is in a Box and cannot move. The opened face is
        // dropped before `data`, as declared in SofelFace above.
        let source: &'static FaceData = unsafe { &*(data.as_ref() as *const FaceData) };
        let mut opened = source.open(index).map_err(face_error)?;
        if let Some((format, bytes)) = &metrics {
            if *format > 1 {
                return Err(ERROR_INVALID_ARGUMENT);
            }
            // SAFETY: `bytes` is in a Box and cannot move. The opened face
            // is dropped before `_metrics` and the boxed allocation remains live.
            let attachment: &'static [u8] = unsafe { &*(bytes.as_ref() as *const [u8]) };
            match format {
                0 => opened.attach_afm(attachment),
                1 => opened.attach_pfm(attachment),
                _ => unreachable!(),
            }
            .map_err(face_error)?;
        }
        Ok(Self {
            opened,
            _metrics: metrics.map(|(_, bytes)| bytes),
            data,
            index,
        })
    }

    pub(crate) fn opened<T>(
        &self,
        query: impl FnOnce(Face<'_>) -> Result<T, i32>,
    ) -> Result<T, i32> {
        query(self.opened.as_face())
    }
}

/// `sofel_face_count`.
///
/// # Safety
/// `data` points to `len` readable bytes; `count` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_count(data: *const u8, len: usize, count: *mut u32) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (data, count) = unsafe { (bytes(data, len), w(count)) };
    status((|| {
        let (data, count) = (some(data)?, some(count)?);
        *count = FaceData::new(data)
            .and_then(|face| face.face_count())
            .map_err(face_error)?;
        Ok(())
    })())
}

/// `sofel_face_create`.
///
/// # Safety
/// `data` points to `len` readable bytes; `error` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_create(
    data: *const u8,
    len: usize,
    index: u32,
    error: *mut i32,
) -> *mut SofelFace {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (data, error) = unsafe { (bytes(data, len), w(error)) };
    let Some(error) = error else {
        return core::ptr::null_mut();
    };
    let result = data.ok_or(ERROR_NULL).and_then(|data| {
        let data = FaceData::new(data).map_err(face_error)?;
        SofelFace::new(data, index, None)
    });
    match result {
        Ok(face) => {
            *error = OK;
            Box::into_raw(Box::new(face))
        }
        Err(code) => {
            *error = code;
            core::ptr::null_mut()
        }
    }
}

/// `sofel_face_destroy`.
///
/// # Safety
/// `face` is NULL or a live handle returned by `sofel_face_create` or `sofel_face_with_metrics`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_destroy(face: *mut SofelFace) {
    if !face.is_null() {
        // SAFETY: the caller owns this handle and destroys it once.
        drop(unsafe { Box::from_raw(face) });
    }
}

fn query_u32(
    face: Option<&SofelFace>,
    out: Option<&mut u32>,
    f: impl FnOnce(Face<'_>) -> Result<u32, i32>,
) -> Status {
    let (face, out) = (some(face)?, some(out)?);
    *out = face.opened(f)?;
    Ok(())
}

/// `sofel_face_num_glyphs`.
///
/// # Safety
/// `face` is live or NULL; `count` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_num_glyphs(face: *const SofelFace, count: *mut u32) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, count) = unsafe { (r(face), w(count)) };
    status(query_u32(face, count, |f| Ok(f.glyph_count())))
}

/// `sofel_face_nominal_glyph`.
///
/// # Safety
/// `face` is live or NULL; `glyph` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_nominal_glyph(
    face: *const SofelFace,
    codepoint: u32,
    glyph: *mut u32,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, glyph) = unsafe { (r(face), w(glyph)) };
    status(query_u32(face, glyph, |f| {
        f.nominal_glyph(codepoint)
            .map(|g| g.0)
            .ok_or(ERROR_NOT_FOUND)
    }))
}

/// `sofel_face_strike_count`.
///
/// # Safety
/// `face` is live or NULL; `count` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_strike_count(face: *const SofelFace, count: *mut u32) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, count) = unsafe { (r(face), w(count)) };
    status(query_u32(face, count, |f| Ok(f.strike_count())))
}

/// `sofel_face_strike`.
///
/// # Safety
/// `face` is live or NULL; both output pointers are writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_strike(
    face: *const SofelFace,
    index: u32,
    x: *mut u32,
    y: *mut u32,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, x, y) = unsafe { (r(face), w(x), w(y)) };
    status((|| {
        let (face, x, y) = (some(face)?, some(x)?, some(y)?);
        let pair = face.opened(|f| f.strike(index).ok_or(ERROR_INVALID_ARGUMENT))?;
        (*x, *y) = pair;
        Ok(())
    })())
}

pub(crate) fn selected(strike: u32) -> Option<u32> {
    (strike != u32::MAX).then_some(strike)
}

/// `sofel_face_h_advance`.
///
/// # Safety
/// `face` is live or NULL; `advance` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_h_advance(
    face: *const SofelFace,
    glyph: u32,
    ppem: u16,
    strike: u32,
    advance: *mut i32,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, advance) = unsafe { (r(face), w(advance)) };
    status((|| {
        let (face, advance) = (some(face)?, some(advance)?);
        *advance = face.opened(|f| {
            f.h_advance(GlyphId(glyph), ppem, selected(strike))
                .map_err(face_error)
        })?;
        Ok(())
    })())
}

/// `sofel_face_kerning`.
///
/// # Safety
/// `face` is live or NULL; both output pointers are writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_kerning(
    face: *const SofelFace,
    left: u32,
    right: u32,
    ppem: u16,
    strike: u32,
    x: *mut i32,
    y: *mut i32,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, x, y) = unsafe { (r(face), w(x), w(y)) };
    status((|| {
        let (face, x, y) = (some(face)?, some(x)?, some(y)?);
        let pair = face.opened(|f| {
            f.kerning(GlyphId(left), GlyphId(right), ppem, selected(strike))
                .map_err(face_error)
        })?;
        (*x, *y) = pair;
        Ok(())
    })())
}

/// `sofel_face_with_metrics`.
///
/// # Safety
/// `face` is live or NULL; `data` points to `len` readable bytes; `error` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_with_metrics(
    face: *const SofelFace,
    data: *const u8,
    len: usize,
    format: u32,
    error: *mut i32,
) -> *mut SofelFace {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, data, error) = unsafe { (r(face), bytes(data, len), w(error)) };
    let Some(error) = error else {
        return core::ptr::null_mut();
    };
    let result = (|| {
        let (face, data) = (some(face)?, some(data)?);
        if format > 1 {
            return Err(ERROR_INVALID_ARGUMENT);
        }
        if !matches!(face.opened.as_face(), Face::Type1(_)) {
            return Err(ERROR_INVALID_ARGUMENT);
        }
        SofelFace::new(
            face.data.as_ref().clone(),
            face.index,
            Some((format, data.to_vec())),
        )
    })();
    match result {
        Ok(face) => {
            *error = OK;
            Box::into_raw(Box::new(face))
        }
        Err(code) => {
            *error = code;
            core::ptr::null_mut()
        }
    }
}

/// `sofel_face_render_glyph`.
///
/// # Safety
/// `face`, `scratch`, and `rasterizer` are live or NULL; the output pointers
/// are writable for their declared capacities and do not alias each other.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_render_glyph(
    face: *const SofelFace,
    glyph: u32,
    ppem: u16,
    strike: u32,
    scratch: *mut SofelOutlineScratch,
    rasterizer: *mut SofelRasterizer,
    pixels: *mut u8,
    capacity: usize,
    len: *mut usize,
    box_: *mut i32,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, scratch, rasterizer, pixels, len, b) = unsafe {
        (
            r(face),
            w(scratch),
            w(rasterizer),
            super::out_array(pixels, capacity),
            w(len),
            ints::<4>(box_),
        )
    };
    let out = BitmapOut { pixels, len, b };
    status((|| {
        let (face, scratch, rasterizer) = (some(face)?, some(scratch)?, some(rasterizer)?);
        out.check()?;
        let image = face.opened(|f| {
            sofel_glyph_render::render_face(
                f,
                GlyphId(glyph),
                ppem,
                selected(strike),
                &mut scratch.scratch,
                &mut rasterizer.raster,
            )
            .map_err(face_render_error)
        })?;
        out.put_bytes(
            PixelBox {
                left: image.left,
                top: image.top,
                width: image.width,
                rows: image.rows,
            },
            &image.pixels,
        )
    })())
}

fn face_render_error(e: FaceRenderError) -> i32 {
    match e {
        FaceRenderError::Face(e) => face_error(e),
        FaceRenderError::Render(super::RenderError::Outline(e)) => outline_error(e),
        FaceRenderError::Render(super::RenderError::Raster(e)) => raster_error(e),
        FaceRenderError::Bitmap => ERROR_INVALID_FONT,
    }
}

/// `sofel_face_outline_draw`.
///
/// # Safety
/// The face and scratch are live or NULL. Callbacks are callable or NULL;
/// `cbox` points to four writable integers and `overlap` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_outline_draw(
    face: *const SofelFace,
    glyph: u32,
    ppem: u16,
    scratch: *mut SofelOutlineScratch,
    move_to: PointFunc,
    line_to: PointFunc,
    quad_to: QuadFunc,
    cubic_to: CubicFunc,
    close: CloseFunc,
    user: *mut core::ffi::c_void,
    cbox: *mut i32,
    overlap: *mut u32,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, scratch, cbox, overlap) =
        unsafe { (r(face), w(scratch), ints::<4>(cbox), w(overlap)) };
    status((|| {
        let (face, scratch, cbox, overlap) =
            (some(face)?, some(scratch)?, some(cbox)?, some(overlap)?);
        let mut pen = CPen::new(move_to, line_to, quad_to, cubic_to, close, user)?;
        let info = face.opened(|f| {
            sofel_glyph_render::draw_face_outline(
                f,
                GlyphId(glyph),
                ppem,
                &mut scratch.scratch,
                &mut pen,
            )
            .map_err(face_render_error)
        })?;
        put_info(info, cbox, overlap);
        Ok(())
    })())
}

/// Whether `face` is one that `sofel_face_outline_load_native` loads:
/// Type 1, CID-keyed Type 1, bare CFF and CEF (sofel ADR 0110).
fn native_face(face: Face<'_>) -> bool {
    matches!(face, Face::Type1(_) | Face::Cid(_) | Face::BareCff(_))
}

/// Whether `face` is one that the automatic hinter of the common face
/// loads: Type 1, CID-keyed Type 1, Type 42, PFR, bare CFF and CEF (sofel
/// ADR 0110). sfnt faces are hinted through `sofel_font_t`.
fn auto_face(face: Face<'_>) -> bool {
    matches!(
        face,
        Face::Type1(_) | Face::Cid(_) | Face::Type42(_) | Face::Pfr(_) | Face::BareCff(_)
    )
}

/// The properties of a load: FreeType's defaults for NULL, and
/// `SOFEL_ERROR_INVALID_ARGUMENT` for values FreeType rejects.
fn hint_properties(properties: Option<&SofelHintProperties>) -> Result<HintProperties, i32> {
    properties.map_or(Ok(HintProperties::default()), |value| value.parse())
}

/// The target and properties of a load on a face it accepts, checked in
/// this order before the load: the face, the target, the properties and
/// a nonzero ppem (root ADR 0100's sizes).
fn hint_inputs(
    accepted: bool,
    target: u32,
    properties: Option<&SofelHintProperties>,
    ppem: u16,
) -> Result<(HintTarget, HintProperties), i32> {
    if !accepted {
        return Err(ERROR_UNSUPPORTED);
    }
    let target = hint_target(target).ok_or(ERROR_INVALID_ARGUMENT)?;
    let properties = hint_properties(properties)?;
    if ppem == 0 {
        return Err(ERROR_INVALID_ARGUMENT);
    }
    Ok((target, properties))
}

/// The square pixel scale of a PostScript face with `units` per em.
fn postscript_scale(ppem: u16, units: u16) -> Result<Scale, i32> {
    if units == 0 {
        return Err(ERROR_INVALID_ARGUMENT);
    }
    let factor = Fixed(div_fix(
        i32::from(ppem).saturating_mul(64),
        i32::from(units),
    ));
    Ok(Scale::Scaled {
        x: factor,
        y: factor,
    })
}

/// The native hinted load of one glyph of a Type 1, CID-keyed Type 1,
/// bare CFF or CEF face into `scratch` (sofel ADR 0110).
fn load_native(
    face: Face<'_>,
    glyph: u32,
    ppem: u16,
    target: HintTarget,
    properties: &HintProperties,
    scratch: &mut Scratch,
) -> Result<(OutlineInfo, i32), i32> {
    let index = || usize::try_from(glyph).map_err(|_| ERROR_INVALID_GLYPH);
    let mut commands = Vec::new();
    let mut pen = FnPen(|command| commands.push(command));
    let drawn = match face {
        Face::Type1(font) => sofel_outline::draw_type1_native_with_properties(
            font,
            index()?,
            postscript_scale(ppem, font.units_per_em())?,
            target,
            properties,
            &mut pen,
        ),
        Face::Cid(font) => sofel_outline::draw_cid_native_with_properties(
            font,
            index()?,
            postscript_scale(ppem, font.units_per_em())?,
            target,
            properties,
            &mut pen,
        ),
        // FreeType's CFF result does not depend on the target.
        Face::BareCff(font) => {
            return sofel_outline::load_bare_cff_hinted(
                font,
                GlyphId(glyph),
                ppem,
                properties,
                scratch,
            )
            .map_err(outline_error);
        }
        _ => return Err(ERROR_UNSUPPORTED),
    }
    .map_err(outline_error)?;
    scratch.load_commands(&commands);
    Ok(drawn)
}

/// The outputs of a hinted load.
struct HintedOut<'a> {
    cbox: &'a mut [i32; 4],
    overlap: &'a mut u32,
    advance: &'a mut i32,
}

impl HintedOut<'_> {
    fn put(self, (info, advance): (OutlineInfo, i32)) {
        *self.advance = advance;
        put_info(info, self.cbox, self.overlap);
    }
}

/// `sofel_face_outline_load_native`.
///
/// # Safety
/// `face` and `scratch` are live or NULL, and no other thread uses
/// `scratch`; `properties` is NULL or readable; `cbox` is NULL or writable
/// for four integers; `overlap` and `advance` are NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_outline_load_native(
    face: *const SofelFace,
    glyph: u32,
    ppem: u16,
    target: u32,
    properties: *const SofelHintProperties,
    scratch: *mut SofelOutlineScratch,
    cbox: *mut i32,
    overlap: *mut u32,
    advance: *mut i32,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, properties, scratch, cbox, overlap, advance) = unsafe {
        (
            r(face),
            r(properties),
            w(scratch),
            ints::<4>(cbox),
            w(overlap),
            w(advance),
        )
    };
    status((|| {
        let (face, scratch) = (some(face)?, some(scratch)?);
        let out = HintedOut {
            cbox: some(cbox)?,
            overlap: some(overlap)?,
            advance: some(advance)?,
        };
        let loaded = face.opened(|f| {
            let (target, properties) = hint_inputs(native_face(f), target, properties, ppem)?;
            load_native(f, glyph, ppem, target, &properties, &mut scratch.scratch)
        })?;
        out.put(loaded);
        Ok(())
    })())
}

/// `sofel_face_autohint_cache_create`.
///
/// # Safety
/// `face` is live or NULL; `properties` is NULL or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_autohint_cache_create(
    face: *const SofelFace,
    properties: *const SofelHintProperties,
) -> *mut SofelAutoHintCache {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, properties) = unsafe { (r(face), r(properties)) };
    let cache = face.ok_or(ERROR_NULL).and_then(|face| {
        face.opened(|f| {
            if !auto_face(f) {
                return Err(ERROR_UNSUPPORTED);
            }
            let properties = hint_properties(properties)?;
            AutoHintCache::for_face(f, &properties).map_err(|_| ERROR_INVALID_ARGUMENT)
        })
    });
    cache.map_or(core::ptr::null_mut(), |cache| {
        Box::into_raw(Box::new(SofelAutoHintCache { cache }))
    })
}

/// `sofel_face_outline_load_auto_hinted`.
///
/// # Safety
/// The requirements are those of [`sofel_face_outline_load_native`];
/// `cache` is NULL or a live cache that no other thread uses.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_outline_load_auto_hinted(
    face: *const SofelFace,
    glyph: u32,
    ppem: u16,
    target: u32,
    cache: *mut SofelAutoHintCache,
    properties: *const SofelHintProperties,
    scratch: *mut SofelOutlineScratch,
    cbox: *mut i32,
    overlap: *mut u32,
    advance: *mut i32,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, cache, properties, scratch, cbox, overlap, advance) = unsafe {
        (
            r(face),
            w(cache),
            r(properties),
            w(scratch),
            ints::<4>(cbox),
            w(overlap),
            w(advance),
        )
    };
    status((|| {
        let (face, cache, scratch) = (some(face)?, some(cache)?, some(scratch)?);
        let out = HintedOut {
            cbox: some(cbox)?,
            overlap: some(overlap)?,
            advance: some(advance)?,
        };
        let loaded = face.opened(|f| {
            let (target, properties) = hint_inputs(auto_face(f), target, properties, ppem)?;
            sofel_outline::load_face_auto_hinted(
                f,
                GlyphId(glyph),
                ppem,
                target,
                &mut cache.cache,
                &properties,
                &mut scratch.scratch,
            )
            .map_err(outline_error)
        })?;
        out.put(loaded);
        Ok(())
    })())
}

/// `sofel_face_font_format`.
///
/// # Safety
/// `face` is live or NULL; both output pointers are writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_font_format(
    face: *const SofelFace,
    name: *mut *const u8,
    len: *mut usize,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, name, len) = unsafe { (r(face), w(name), w(len)) };
    status((|| {
        let (face, name, len) = (some(face)?, some(name)?, some(len)?);
        let format = face.opened(|f| Ok(f.font_format()))?;
        (*name, *len) = (format.as_ptr(), format.len());
        Ok(())
    })())
}

/// `SOFEL_BDF_PROPERTY_ATOM`, as FreeType's `BDF_PROPERTY_TYPE_ATOM`.
const BDF_ATOM: i32 = 1;
/// `SOFEL_BDF_PROPERTY_INTEGER`.
const BDF_INTEGER: i32 = 2;
/// `SOFEL_BDF_PROPERTY_CARDINAL`.
const BDF_CARDINAL: i32 = 3;

/// `sofel_face_bdf_property`.
///
/// # Safety
/// `face` is live or NULL; `name` points to `name_len` readable bytes;
/// every output pointer is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_bdf_property(
    face: *const SofelFace,
    name: *const u8,
    name_len: usize,
    kind: *mut i32,
    atom: *mut *const u8,
    atom_len: *mut usize,
    value: *mut i64,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, name, kind, atom, atom_len, value) = unsafe {
        (
            r(face),
            bytes(name, name_len),
            w(kind),
            w(atom),
            w(atom_len),
            w(value),
        )
    };
    status((|| {
        let (face, name) = (some(face)?, some(name)?);
        let (kind, atom, atom_len, value) =
            (some(kind)?, some(atom)?, some(atom_len)?, some(value)?);
        face.opened(|f| {
            let Face::Bitmap(bitmap) = f else {
                return Err(ERROR_NOT_FOUND);
            };
            let (k, text, number) = match bitmap.bdf_property(name).ok_or(ERROR_NOT_FOUND)? {
                BdfProperty::Atom(text) => (BDF_ATOM, text, 0),
                BdfProperty::Integer(n) => (BDF_INTEGER, None, i64::from(n)),
                BdfProperty::Cardinal(n) => (BDF_CARDINAL, None, i64::from(n)),
            };
            *kind = k;
            (*atom, *atom_len) = text.map_or((core::ptr::null(), 0), |t| (t.as_ptr(), t.len()));
            *value = number;
            Ok(())
        })
    })())
}

/// `sofel_face_bdf_charset_id`.
///
/// # Safety
/// `face` is live or NULL; every output pointer is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_bdf_charset_id(
    face: *const SofelFace,
    encoding: *mut *const u8,
    encoding_len: *mut usize,
    registry: *mut *const u8,
    registry_len: *mut usize,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, encoding, encoding_len, registry, registry_len) = unsafe {
        (
            r(face),
            w(encoding),
            w(encoding_len),
            w(registry),
            w(registry_len),
        )
    };
    status((|| {
        let face = some(face)?;
        let (encoding, encoding_len) = (some(encoding)?, some(encoding_len)?);
        let (registry, registry_len) = (some(registry)?, some(registry_len)?);
        face.opened(|f| {
            let Face::Bitmap(bitmap) = f else {
                return Err(ERROR_NOT_FOUND);
            };
            let (e, g) = bitmap.bdf_charset_id().ok_or(ERROR_NOT_FOUND)?;
            (*encoding, *encoding_len) = (e.as_ptr(), e.len());
            (*registry, *registry_len) = (g.as_ptr(), g.len());
            Ok(())
        })
    })())
}

/// `sofel_face_bitmap_charmaps`.
///
/// # Safety
/// `face` is live or NULL; `out` is NULL with `capacity` 0 or has room for
/// `3 * capacity` values; `len` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_bitmap_charmaps(
    face: *const SofelFace,
    out: *mut i32,
    capacity: usize,
    len: *mut usize,
) -> i32 {
    let Some(values) = capacity.checked_mul(3) else {
        return ERROR_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, out, len) = unsafe { (r(face), crate::out_array(out, values), w(len)) };
    status((|| {
        let (face, out, len) = (some(face)?, some(out)?, some(len)?);
        let charmaps = face.opened(|f| match f {
            Face::Bitmap(bitmap) => Ok(bitmap.ft_charmaps()),
            _ => Err(ERROR_NOT_FOUND),
        })?;
        *len = charmaps.len();
        if charmaps.len() > capacity {
            return Err(crate::ERROR_BUFFER_TOO_SMALL);
        }
        for (slot, c) in out.as_chunks_mut::<3>().0.iter_mut().zip(&charmaps) {
            *slot = [i32::from(c.platform_id), i32::from(c.encoding_id), c.format];
        }
        Ok(())
    })())
}

/// `sofel_face_track_kerning`.
///
/// # Safety
/// `face` is live or NULL; `kerning_16_16` is writable or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_face_track_kerning(
    face: *const SofelFace,
    point_size_16_16: i32,
    degree: i32,
    kerning_16_16: *mut i32,
) -> i32 {
    // SAFETY: the caller's pointer conditions are checked by the helpers.
    let (face, kerning) = unsafe { (r(face), w(kerning_16_16)) };
    status((|| {
        let (face, kerning) = (some(face)?, some(kerning)?);
        *kerning = face.opened(|f| match f {
            Face::Type1(type1) => type1
                .track_kerning(Fixed(point_size_16_16), degree)
                .map(|k| k.0)
                .ok_or(ERROR_NOT_FOUND),
            _ => Err(ERROR_NOT_FOUND),
        })?;
        Ok(())
    })())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn adr0100_i3_face_handle_shares_read_only_queries() {
        let bytes = include_bytes!("../../sofel-bitmapfont/tests/data/mono.bdf");
        let face = SofelFace::new(FaceData::new(bytes).expect("BDF"), 0, None).expect("face");
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..32 {
                        assert_eq!(
                            face.opened(|f| Ok(f.nominal_glyph(65).map(|g| g.0))),
                            Ok(Some(1))
                        );
                    }
                });
            }
        });
    }
}
