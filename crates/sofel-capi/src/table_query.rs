//! C ABI for the table queries of sofel ADR 0189: `meta`, GPOS `size`,
//! GDEF classes and attachment points, `ssXX` and `cvXX` FeatureParams,
//! GSUB alternates and `feat`.

use sofel_font::read::{GlyphId, Tag};
use sofel_font::{AatSelector, GlyphClass, LayoutTable};

use crate::{
    ERROR_INVALID_ARGUMENT, ERROR_NOT_FOUND, SofelFont, Status, out_array, r, some, status, w,
};

/// `sofel_size_params_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SofelSizeParams {
    design_size: u16,
    subfamily_id: u16,
    subfamily_name_id: u16,
    range_start: u16,
    range_end: u16,
}

/// `sofel_feature_name_ids_t`: `SOFEL_NAME_ID_NONE` for a name the
/// feature does not have.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SofelFeatureNameIds {
    label: u32,
    tooltip: u32,
    sample: u32,
    first_param_label: u32,
    num_named_parameters: u32,
}

/// `sofel_glyph_range_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SofelGlyphRange {
    first: u32,
    last: u32,
}

/// `sofel_aat_selector_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SofelAatSelector {
    name_id: u16,
    enable: u16,
    disable: u16,
}

/// `SOFEL_NAME_ID_NONE`.
const NAME_ID_NONE: u32 = 0xFFFF_FFFF;
/// `SOFEL_AAT_NO_SELECTOR_INDEX`.
const NO_SELECTOR_INDEX: u32 = 0xFFFF;

fn table(tag: u32) -> Result<LayoutTable, i32> {
    match tag {
        t if t == Tag::new(b"GSUB").to_u32() => Ok(LayoutTable::Gsub),
        t if t == Tag::new(b"GPOS").to_u32() => Ok(LayoutTable::Gpos),
        _ => Err(ERROR_INVALID_ARGUMENT),
    }
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Copies the page `query` gives into `out` with `map`, through a buffer
/// of at most the total (a Single subtable of `glyph_alternates` writes
/// whatever the start), and stores the counts.
fn copy_page<T: Copy, U>(
    out: &mut [U],
    written: &mut u32,
    total: &mut u32,
    fill: T,
    query: impl Fn(&mut [T]) -> (usize, usize),
    map: impl Fn(T) -> U,
) {
    let (_, count) = query(&mut []);
    let mut buffer = vec![fill; count.min(out.len())];
    let (copied, count) = query(&mut buffer);
    for (dest, value) in out.iter_mut().zip(buffer.into_iter().take(copied)) {
        *dest = map(value);
    }
    *written = to_u32(copied);
    *total = to_u32(count);
}

/// One page of the `meta` tags (sofel ADR 0189).
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_meta_tags(
    font: *const SofelFont,
    start: u32,
    tags: *mut u32,
    capacity: u32,
    written: *mut u32,
    total: *mut u32,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, tags, written, total) = unsafe {
        (
            r(font),
            out_array(tags, usize::try_from(capacity).unwrap_or(usize::MAX)),
            w(written),
            w(total),
        )
    };
    status((|| -> Status {
        let (font, tags, written, total) = (some(font)?, some(tags)?, some(written)?, some(total)?);
        copy_page(
            tags,
            written,
            total,
            Tag::new(&[0; 4]),
            |out| font.font.meta_tags(start, out),
            Tag::to_u32,
        );
        Ok(())
    })())
}

/// The data of the first `meta` record with a tag, without copying.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_meta_entry(
    font: *const SofelFont,
    tag: u32,
    data: *mut *const u8,
    length: *mut usize,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, data, length) = unsafe { (r(font), w(data), w(length)) };
    status((|| -> Status {
        let (font, data, length) = (some(font)?, some(data)?, some(length)?);
        let entry = font
            .font
            .meta_entry(Tag::from_u32(tag))
            .ok_or(ERROR_NOT_FOUND)?;
        (*data, *length) = (entry.as_ptr(), entry.len());
        Ok(())
    })())
}

/// The GPOS `size` values.
///
/// # Safety
///
/// `font` is NULL or live; `params` is NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_size_params(
    font: *const SofelFont,
    params: *mut SofelSizeParams,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, params) = unsafe { (r(font), w(params)) };
    status((|| -> Status {
        let (font, params) = (some(font)?, some(params)?);
        let p = font.font.size_params().ok_or(ERROR_NOT_FOUND)?;
        *params = SofelSizeParams {
            design_size: p.design_size,
            subfamily_id: p.subfamily_id,
            subfamily_name_id: p.subfamily_name_id,
            range_start: p.range_start,
            range_end: p.range_end,
        };
        Ok(())
    })())
}

/// The GDEF GlyphClassDef class of a glyph.
///
/// # Safety
///
/// `font` is NULL or live; `class` is NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_glyph_class(
    font: *const SofelFont,
    glyph: u32,
    class: *mut u16,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, class) = unsafe { (r(font), w(class)) };
    status((|| -> Status {
        let (font, class) = (some(font)?, some(class)?);
        *class = font.font.glyph_class(GlyphId(glyph)).0;
        Ok(())
    })())
}

/// One page of the glyph ranges of a GDEF class.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_glyphs_in_class(
    font: *const SofelFont,
    class: u16,
    start: u32,
    ranges: *mut SofelGlyphRange,
    capacity: u32,
    written: *mut u32,
    total: *mut u32,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, ranges, written, total) = unsafe {
        (
            r(font),
            out_array(ranges, usize::try_from(capacity).unwrap_or(usize::MAX)),
            w(written),
            w(total),
        )
    };
    status((|| -> Status {
        let (font, ranges, written, total) =
            (some(font)?, some(ranges)?, some(written)?, some(total)?);
        let all: Vec<SofelGlyphRange> = font
            .font
            .glyphs_in_class(GlyphClass(class))
            .map(|r| SofelGlyphRange {
                first: r.start().0,
                last: r.end().0,
            })
            .collect();
        let from = usize::try_from(start).unwrap_or(usize::MAX).min(all.len());
        let rest = all.get(from..).unwrap_or_default();
        let copied = rest.len().min(ranges.len());
        ranges
            .iter_mut()
            .zip(rest.iter())
            .for_each(|(dest, range)| *dest = *range);
        *written = to_u32(copied);
        *total = to_u32(all.len());
        Ok(())
    })())
}

/// The `name` IDs of an `ssXX` or `cvXX` feature.
///
/// # Safety
///
/// `font` is NULL or live; `ids` is NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_feature_name_ids(
    font: *const SofelFont,
    table_tag: u32,
    feature_index: u32,
    ids: *mut SofelFeatureNameIds,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, ids) = unsafe { (r(font), w(ids)) };
    status((|| -> Status {
        let (font, ids) = (some(font)?, some(ids)?);
        let table = table(table_tag)?;
        let n = font
            .font
            .feature_name_ids(table, feature_index)
            .ok_or(ERROR_NOT_FOUND)?;
        let id = |v: Option<u16>| v.map_or(NAME_ID_NONE, u32::from);
        *ids = SofelFeatureNameIds {
            label: id(n.label),
            tooltip: id(n.tooltip),
            sample: id(n.sample),
            first_param_label: id(n.first_param_label),
            num_named_parameters: u32::from(n.num_named_parameters),
        };
        Ok(())
    })())
}

/// One page of the characters of a `cvXX` feature.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_feature_characters(
    font: *const SofelFont,
    table_tag: u32,
    feature_index: u32,
    start: u32,
    characters: *mut u32,
    capacity: u32,
    written: *mut u32,
    total: *mut u32,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, characters, written, total) = unsafe {
        (
            r(font),
            out_array(characters, usize::try_from(capacity).unwrap_or(usize::MAX)),
            w(written),
            w(total),
        )
    };
    status((|| -> Status {
        let (font, characters, written, total) =
            (some(font)?, some(characters)?, some(written)?, some(total)?);
        let table = table(table_tag)?;
        copy_page(
            characters,
            written,
            total,
            0,
            |out| {
                font.font
                    .feature_characters(table, feature_index, start, out)
            },
            |c| c,
        );
        Ok(())
    })())
}

/// One page of the GDEF attachment points of a glyph.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_attach_points(
    font: *const SofelFont,
    glyph: u32,
    start: u32,
    points: *mut u16,
    capacity: u32,
    written: *mut u32,
    total: *mut u32,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, points, written, total) = unsafe {
        (
            r(font),
            out_array(points, usize::try_from(capacity).unwrap_or(usize::MAX)),
            w(written),
            w(total),
        )
    };
    status((|| -> Status {
        let (font, points, written, total) =
            (some(font)?, some(points)?, some(written)?, some(total)?);
        copy_page(
            points,
            written,
            total,
            0,
            |out| font.font.attach_points(GlyphId(glyph), start, out),
            |p| p,
        );
        Ok(())
    })())
}

/// One page of the alternates of a glyph in a GSUB lookup.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_glyph_alternates(
    font: *const SofelFont,
    lookup_index: u32,
    glyph: u32,
    start: u32,
    glyphs: *mut u32,
    capacity: u32,
    written: *mut u32,
    total: *mut u32,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, glyphs, written, total) = unsafe {
        (
            r(font),
            out_array(glyphs, usize::try_from(capacity).unwrap_or(usize::MAX)),
            w(written),
            w(total),
        )
    };
    status((|| -> Status {
        let (font, glyphs, written, total) =
            (some(font)?, some(glyphs)?, some(written)?, some(total)?);
        copy_page(
            glyphs,
            written,
            total,
            GlyphId(0),
            |out| {
                font.font
                    .glyph_alternates(lookup_index, GlyphId(glyph), start, out)
            },
            |g| g.0,
        );
        Ok(())
    })())
}

/// One page of the `feat` feature types.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_aat_feature_types(
    font: *const SofelFont,
    start: u32,
    types: *mut u16,
    capacity: u32,
    written: *mut u32,
    total: *mut u32,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, types, written, total) = unsafe {
        (
            r(font),
            out_array(types, usize::try_from(capacity).unwrap_or(usize::MAX)),
            w(written),
            w(total),
        )
    };
    status((|| -> Status {
        let (font, types, written, total) =
            (some(font)?, some(types)?, some(written)?, some(total)?);
        copy_page(
            types,
            written,
            total,
            0,
            |out| font.font.aat_feature_types(start, out),
            |t| t,
        );
        Ok(())
    })())
}

/// The `name` ID of a `feat` feature type.
///
/// # Safety
///
/// `font` is NULL or live; `name_id` is NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_aat_feature_name_id(
    font: *const SofelFont,
    feature_type: u16,
    name_id: *mut u16,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, name_id) = unsafe { (r(font), w(name_id)) };
    status((|| -> Status {
        let (font, name_id) = (some(font)?, some(name_id)?);
        *name_id = font.font.aat_feature_name_id(feature_type);
        Ok(())
    })())
}

/// One page of the settings of a `feat` feature type.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_font_aat_feature_selectors(
    font: *const SofelFont,
    feature_type: u16,
    start: u32,
    selectors: *mut SofelAatSelector,
    capacity: u32,
    written: *mut u32,
    total: *mut u32,
    default_index: *mut u32,
) -> i32 {
    // SAFETY: the caller's conditions.
    let (font, selectors, written, total, default_index) = unsafe {
        (
            r(font),
            out_array(selectors, usize::try_from(capacity).unwrap_or(usize::MAX)),
            w(written),
            w(total),
            w(default_index),
        )
    };
    status((|| -> Status {
        let (font, selectors, written, total, default_index) = (
            some(font)?,
            some(selectors)?,
            some(written)?,
            some(total)?,
            some(default_index)?,
        );
        let query =
            |out: &mut [AatSelector]| font.font.aat_feature_selectors(feature_type, start, out);
        copy_page(
            selectors,
            written,
            total,
            AatSelector::default(),
            |out| {
                let page = query(out);
                (page.written, page.total)
            },
            |s| SofelAatSelector {
                name_id: s.name_id,
                enable: s.enable,
                disable: s.disable,
            },
        );
        *default_index = query(&mut [])
            .default_index
            .map_or(NO_SELECTOR_INDEX, u32::from);
        Ok(())
    })())
}
