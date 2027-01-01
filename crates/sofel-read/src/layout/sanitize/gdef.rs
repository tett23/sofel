//! GDEF load-time checks, following HarfBuzz's GDEF sanitizer (ADR 0059).

use super::{
    children::{Budget, take_rem},
    lookups::{class_bytes_rem, coverage_rem},
    target,
};
use crate::be;
use crate::device::Device;
use crate::gdef::{Gdef, VERSION_1_2, VERSION_1_3, VERSION_1_4};
use crate::layout::{counted, uint};

fn attachment_points(data: &[u8], rem: &mut usize) -> bool {
    counted(data, 0, 2, 2).is_ok_and(|(_, records)| take_rem(rem, records.len()))
}

fn attach_list(data: &[u8], rem: &mut usize) -> bool {
    let Some(coverage_offset) = be::u16_at(data, 0) else {
        return false;
    };
    if !target(data, u32::from(coverage_offset), |d| coverage_rem(d, rem)) {
        return false;
    }
    let Ok((_, records)) = counted(data, 2, 2, 2) else {
        return false;
    };
    take_rem(rem, records.len())
        && records.as_chunks::<2>().0.iter().all(|r| {
            let off = u32::from(u16::from_be_bytes(*r));
            target(data, off, |d| attachment_points(d, rem))
        })
}

fn caret(data: &[u8], rem: &mut usize) -> bool {
    let Some(format) = be::u16_at(data, 0) else {
        return false;
    };
    match format {
        1 | 2 => data.get(..4).is_some(),
        3 => {
            let Some(offset) = be::u16_at(data, 4) else {
                return false;
            };
            target(data, u32::from(offset), |d| {
                Device::new(d).is_ok_and(|view| {
                    !(1..=3).contains(&view.delta_format()) || take_rem(rem, view.data().len())
                })
            })
        }
        _ => true,
    }
}

fn lig_glyph(data: &[u8], rem: &mut usize) -> bool {
    let Ok((_, records)) = counted(data, 0, 2, 2) else {
        return false;
    };
    take_rem(rem, records.len())
        && records.as_chunks::<2>().0.iter().all(|r| {
            let off = u32::from(u16::from_be_bytes(*r));
            target(data, off, |d| caret(d, rem))
        })
}

fn lig_caret_list<const WIDE: bool>(data: &[u8], rem: &mut usize) -> bool {
    let (count_at, width) = if WIDE { (4, 3) } else { (2, 2) };
    let Some(coverage_offset) = uint(data, 0, if WIDE { 4 } else { 2 }) else {
        return false;
    };
    if !target(data, coverage_offset, |d| coverage_rem(d, rem)) {
        return false;
    }
    let Ok((_, records)) = counted(data, count_at, width, width) else {
        return false;
    };
    take_rem(rem, records.len())
        && records
            .chunks_exact(width)
            .all(|r| uint(r, 0, width).is_some_and(|off| target(data, off, |d| lig_glyph(d, rem))))
}

fn mark_sets(data: &[u8], rem: &mut usize) -> bool {
    let Some(format) = be::u16_at(data, 0) else {
        return false;
    };
    if format != 1 {
        return true;
    }
    let Ok((_, records)) = counted(data, 2, 2, 4) else {
        return false;
    };
    take_rem(rem, records.len())
        && records.as_chunks::<4>().0.iter().all(|r| {
            let off = u32::from_be_bytes(*r);
            target(data, off, |d| coverage_rem(d, rem))
        })
}

fn var_region_list(data: &[u8], rem: &mut usize) -> bool {
    let (Some(axes), Some(regions)) = (be::u16_at(data, 0), be::u16_at(data, 2)) else {
        return false;
    };
    let size = usize::from(axes)
        .checked_mul(usize::from(regions))
        .and_then(|n| n.checked_mul(6))
        .and_then(|n| n.checked_add(4));
    size.is_some_and(|size| data.get(..size).is_some() && take_rem(rem, size.saturating_sub(4)))
}

fn var_data(data: &[u8], rem: &mut usize) -> bool {
    let (Some(rows), Some(word_count), Some(regions)) = (
        be::u16_at(data, 0),
        be::u16_at(data, 2),
        be::u16_at(data, 4),
    ) else {
        return false;
    };
    let words = usize::from(word_count & 0x7fff);
    let regions = usize::from(regions);
    if words > regions {
        return false;
    }
    let (large, small) = if word_count & 0x8000 == 0 {
        (2, 1)
    } else {
        (4, 2)
    };
    let size = regions
        .checked_mul(2)
        .and_then(|n| n.checked_add(6))
        .and_then(|header| {
            words
                .checked_mul(large)
                .and_then(|n| {
                    regions
                        .checked_sub(words)
                        .and_then(|remaining| remaining.checked_mul(small))
                        .and_then(|m| n.checked_add(m))
                })
                .and_then(|row| row.checked_mul(usize::from(rows)))
                .and_then(|all| header.checked_add(all))
        });
    size.is_some_and(|size| {
        data.get(..size).is_some()
            && take_rem(rem, regions.saturating_mul(2))
            && take_rem(
                rem,
                size.saturating_sub(6)
                    .saturating_sub(regions.saturating_mul(2)),
            )
    })
}

fn variation_store(data: &[u8], rem: &mut usize) -> bool {
    if be::u16_at(data, 0) != Some(1) {
        return false;
    }
    let (Some(regions), Some(count)) = (be::u32_at(data, 2), be::u16_at(data, 6)) else {
        return false;
    };
    let count = usize::from(count);
    if !target(data, regions, |d| var_region_list(d, rem))
        || !take_rem(rem, count.saturating_mul(4))
    {
        return false;
    }
    let Some(rows) = be::slice_at(data, 8, count.saturating_mul(4)) else {
        return false;
    };
    rows.as_chunks::<4>().0.iter().all(|r| {
        let off = u32::from_be_bytes(*r);
        target(data, off, |d| var_data(d, rem))
    })
}

#[inline]
fn narrow_target(
    data: &[u8],
    field: usize,
    rem: &mut usize,
    check: fn(&[u8], &mut usize) -> bool,
) -> bool {
    let offset = u32::from(be::u16_at(data, field).unwrap_or(0));
    target(data, offset, |d| check(d, rem))
}

#[inline]
fn wide_target(
    data: &[u8],
    field: usize,
    current: &mut bool,
    rem: &mut usize,
    check: fn(&[u8], &mut usize) -> bool,
) {
    let offset = be::u32_at(data, field).unwrap_or(0);
    if offset != 0 {
        *current = target(data, offset, |d| check(d, rem));
    }
}

/// Whether HarfBuzz can use this GDEF table during shaping.
pub(super) fn assess(data: &[u8]) -> bool {
    let Ok(header) = Gdef::new(data) else {
        return false;
    };
    let version = header.version();
    let mut rem = Budget::new(data.len()).0;
    let header_bytes = if version >= VERSION_1_4 {
        38
    } else if version >= VERSION_1_3 {
        18
    } else if version >= VERSION_1_2 {
        14
    } else {
        12
    };
    if !take_rem(&mut rem, header_bytes) {
        return false;
    }
    let mut glyph_class_def_ok = narrow_target(data, 4, &mut rem, class_bytes_rem);
    let mut attach_list_ok = narrow_target(data, 6, &mut rem, attach_list);
    let mut lig_caret_list_ok = narrow_target(data, 8, &mut rem, lig_caret_list::<false>);
    let mut mark_attach_class_def_ok = narrow_target(data, 10, &mut rem, class_bytes_rem);
    let mut mark_sets_ok = version < VERSION_1_2 || narrow_target(data, 12, &mut rem, mark_sets);
    if version >= VERSION_1_4 {
        wide_target(data, 18, &mut glyph_class_def_ok, &mut rem, class_bytes_rem);
        wide_target(data, 22, &mut attach_list_ok, &mut rem, attach_list);
        wide_target(
            data,
            26,
            &mut lig_caret_list_ok,
            &mut rem,
            lig_caret_list::<true>,
        );
        wide_target(
            data,
            30,
            &mut mark_attach_class_def_ok,
            &mut rem,
            class_bytes_rem,
        );
        wide_target(data, 34, &mut mark_sets_ok, &mut rem, mark_sets);
    }
    glyph_class_def_ok
        && attach_list_ok
        && lig_caret_list_ok
        && mark_attach_class_def_ok
        && mark_sets_ok
        && (version < VERSION_1_3
            || target(data, header.item_var_store_offset().unwrap_or(0), |d| {
                variation_store(d, &mut rem)
            }))
}
