//! C ABI for the JSTF queries (ADR 0114).

use sofel_font::jstf::Jstf;
use sofel_font::read::Tag;
use sofel_font::read::jstf::{JstfModKind, JstfSide};

use crate::{ERROR_INVALID_ARGUMENT, SofelFont, Status, out_array, r, some, status, w};

/// The language of a C call: 0 for the default language system.
fn language(tag: u32) -> Option<Tag> {
    (tag != 0).then(|| Tag::from_u32(tag))
}

fn side(value: i32) -> Result<JstfSide, i32> {
    match value {
        0 => Ok(JstfSide::Shrinkage),
        1 => Ok(JstfSide::Extension),
        _ => Err(ERROR_INVALID_ARGUMENT),
    }
}

/// The list of `table_tag` (GSUB or GPOS) and `enable` (1) or disable
/// (0).
fn mod_kind(table_tag: u32, enable: i32) -> Result<JstfModKind, i32> {
    let gpos = match table_tag {
        t if t == Tag::new(b"GSUB").to_u32() => false,
        t if t == Tag::new(b"GPOS").to_u32() => true,
        _ => return Err(ERROR_INVALID_ARGUMENT),
    };
    match (gpos, enable) {
        (false, 1) => Ok(JstfModKind::EnableGsub),
        (false, 0) => Ok(JstfModKind::DisableGsub),
        (true, 1) => Ok(JstfModKind::EnableGpos),
        (true, 0) => Ok(JstfModKind::DisableGpos),
        _ => Err(ERROR_INVALID_ARGUMENT),
    }
}

/// Copies the page of `values` from `start` into `out`, and the counts.
fn page<T: Copy>(values: &[T], start: usize, out: &mut [T], stored: &mut usize, total: &mut usize) {
    *total = values.len();
    let src = values.get(start..).unwrap_or(&[]);
    let count = src.len().min(out.len());
    for (dest, source) in out.iter_mut().zip(src.iter()).take(count) {
        *dest = *source;
    }
    *stored = count;
}

/// The values of a list query on the font's JSTF, empty without it.
fn values<T>(font: &SofelFont, get: impl FnOnce(Jstf<'_>) -> Vec<T>) -> Vec<T> {
    font.font.jstf().map(get).unwrap_or_default()
}

/// Whether the font has a JSTF table of version 1.0.
///
/// # Safety
///
/// `font` is NULL or live; `has_data` is NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_jstf_has_data(font: *const SofelFont, has_data: *mut i32) -> i32 {
    // SAFETY: the caller supplies a live font and a writable output.
    let (font, has_data) = unsafe { (r(font), w(has_data)) };
    status((|| -> Status {
        let font = some(font)?;
        *some(has_data)? = i32::from(font.font.jstf().is_some());
        Ok(())
    })())
}

/// Copy a page of the JSTF script tags.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_jstf_scripts(
    font: *const SofelFont,
    start: usize,
    tags: *mut u32,
    capacity: usize,
    stored: *mut usize,
    total: *mut usize,
) -> i32 {
    // SAFETY: the caller supplies a live font and disjoint writable outputs.
    let (font, tags, stored, total) =
        unsafe { (r(font), out_array(tags, capacity), w(stored), w(total)) };
    status((|| -> Status {
        let font = some(font)?;
        let (tags, stored, total) = (some(tags)?, some(stored)?, some(total)?);
        let list = values(font, |j| j.scripts().map(Tag::to_u32).collect());
        page(&list, start, tags, stored, total);
        Ok(())
    })())
}

/// Copy a page of the extender glyphs of a JSTF script.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_jstf_extender_glyphs(
    font: *const SofelFont,
    script: u32,
    start: usize,
    glyphs: *mut u32,
    capacity: usize,
    stored: *mut usize,
    total: *mut usize,
) -> i32 {
    // SAFETY: the caller supplies a live font and disjoint writable outputs.
    let (font, glyphs, stored, total) =
        unsafe { (r(font), out_array(glyphs, capacity), w(stored), w(total)) };
    status((|| -> Status {
        let font = some(font)?;
        let (glyphs, stored, total) = (some(glyphs)?, some(stored)?, some(total)?);
        let list = values(font, |j| {
            j.extender_glyphs(Tag::from_u32(script))
                .iter()
                .map(|g| g.0)
                .collect()
        });
        page(&list, start, glyphs, stored, total);
        Ok(())
    })())
}

/// Copy a page of the language system tags of a JSTF script.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_jstf_languages(
    font: *const SofelFont,
    script: u32,
    start: usize,
    tags: *mut u32,
    capacity: usize,
    stored: *mut usize,
    total: *mut usize,
) -> i32 {
    // SAFETY: the caller supplies a live font and disjoint writable outputs.
    let (font, tags, stored, total) =
        unsafe { (r(font), out_array(tags, capacity), w(stored), w(total)) };
    status((|| -> Status {
        let font = some(font)?;
        let (tags, stored, total) = (some(tags)?, some(stored)?, some(total)?);
        let list = values(font, |j| {
            j.languages(Tag::from_u32(script))
                .map(Tag::to_u32)
                .collect()
        });
        page(&list, start, tags, stored, total);
        Ok(())
    })())
}

/// The number of priorities of a JSTF language system.
///
/// # Safety
///
/// `font` is NULL or live; `count` is NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_jstf_priority_count(
    font: *const SofelFont,
    script: u32,
    language_tag: u32,
    count: *mut usize,
) -> i32 {
    // SAFETY: the caller supplies a live font and a writable output.
    let (font, count) = unsafe { (r(font), w(count)) };
    status((|| -> Status {
        let font = some(font)?;
        let count = some(count)?;
        *count = font.font.jstf().map_or(0, |j| {
            j.priority_count(Tag::from_u32(script), language(language_tag))
        });
        Ok(())
    })())
}

/// Copy a page of the lookup indices of one list of a JSTF priority.
///
/// # Safety
///
/// `font` is NULL or live; outputs are NULL or writable for the given
/// capacity and do not alias one another.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_jstf_priority_lookups(
    font: *const SofelFont,
    script: u32,
    language_tag: u32,
    priority: usize,
    side_value: i32,
    table_tag: u32,
    enable: i32,
    start: usize,
    lookups: *mut u16,
    capacity: usize,
    stored: *mut usize,
    total: *mut usize,
) -> i32 {
    // SAFETY: the caller supplies a live font and disjoint writable outputs.
    let (font, lookups, stored, total) =
        unsafe { (r(font), out_array(lookups, capacity), w(stored), w(total)) };
    status((|| -> Status {
        let font = some(font)?;
        let (lookups, stored, total) = (some(lookups)?, some(stored)?, some(total)?);
        let (side, kind) = (side(side_value)?, mod_kind(table_tag, enable)?);
        let list = values(font, |j| {
            j.priority(Tag::from_u32(script), language(language_tag), priority)
                .map(|p| p.lookups(side, kind))
                .unwrap_or_default()
        });
        page(&list, start, lookups, stored, total);
        Ok(())
    })())
}

/// The number of JstfMax lookups of one side of a JSTF priority.
///
/// # Safety
///
/// `font` is NULL or live; `count` is NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sofel_jstf_max_lookup_count(
    font: *const SofelFont,
    script: u32,
    language_tag: u32,
    priority: usize,
    side_value: i32,
    count: *mut usize,
) -> i32 {
    // SAFETY: the caller supplies a live font and a writable output.
    let (font, count) = unsafe { (r(font), w(count)) };
    status((|| -> Status {
        let font = some(font)?;
        let count = some(count)?;
        let side = side(side_value)?;
        *count = font
            .font
            .jstf()
            .and_then(|j| j.priority(Tag::from_u32(script), language(language_tag), priority))
            .map_or(0, |p| p.max_lookup_count(side));
        Ok(())
    })())
}
