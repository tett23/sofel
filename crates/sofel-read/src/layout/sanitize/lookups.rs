//! Traverse the LookupList before building shaping accelerators.
use super::super::{Coverage, Lookup, LookupList, uint};
use super::{
    children::{self, Budget},
    target,
};
use crate::{ReadError, be, gpos, gsub};

fn coverage(data: &[u8], budget: &mut Budget) -> bool {
    match Coverage::new(data) {
        Ok(c) => budget.take(c.records.len()),
        Err(ReadError::UnknownFormat(_)) => true,
        Err(_) => false,
    }
}

pub(super) fn class_bytes(data: &[u8], budget: &mut Budget) -> bool {
    match super::super::ClassDef::new(data) {
        Ok(c) => budget.take(c.records.len()),
        Err(ReadError::UnknownFormat(_)) => true,
        Err(_) => false,
    }
}

fn known(ty: u16, positioning: bool) -> bool {
    (1..=if positioning { 9 } else { 8 }).contains(&ty)
}

fn subtable_body(data: &[u8], ty: u16, positioning: bool, budget: &mut Budget) -> bool {
    let Some(fmt) = be::u16_at(data, 0) else {
        return false;
    };
    let mut mark_lig_ok = false;
    let parsed = if positioning {
        gpos::parse_for_sanitize(ty, data).map(|view| {
            if let gpos::PosSubtable::MarkLig { ref ligatures, .. } = view {
                mark_lig_ok = ligatures.has_data();
            }
            children::pos(view, data, fmt, budget)
        })
    } else {
        gsub::parse_for_sanitize(ty, data).map(|view| children::subst(view, fmt, budget))
    };
    match parsed {
        Err(ReadError::UnknownFormat(_)) => return true,
        Err(_) => return false,
        Ok(false) => return false,
        Ok(true) => (),
    }
    if ty == 1 && matches!(fmt, 1 | 3) {
        return true;
    }
    let context = if positioning { (7, 8) } else { (5, 6) };
    if (ty == context.0 || ty == context.1) && matches!(fmt, 3 | 6) {
        return true;
    }
    let wide = match (positioning, ty) {
        (false, 1) | (true, 1 | 2) => fmt >= 3,
        (_, t) if t == context.0 || t == context.1 => fmt >= 4,
        _ => fmt == 2,
    };
    let width: usize = if wide { 4 } else { 2 };
    let mut reference = |field: usize, check: fn(&[u8], &mut Budget) -> bool| {
        uint(data, field, width).is_some_and(|off| target(data, off, |d| check(d, budget)))
    };
    if !reference(2, coverage) {
        return false;
    }
    if matches!(fmt, 2 | 5) && (ty == context.0 || ty == context.1) {
        let count = if ty == context.0 { 1 } else { 3 };
        return (1usize..=count)
            .all(|i| reference(2usize.saturating_add(i.saturating_mul(width)), class_bytes));
    }
    if positioning && matches!(ty, 4..=6) {
        return reference(2usize.saturating_add(width), coverage)
            && marks(data, ty, wide, mark_lig_ok, budget);
    }
    true
}

fn extension_subtable(data: &[u8], positioning: bool, extension: u16, budget: &mut Budget) -> bool {
    let Some(fmt) = be::u16_at(data, 0) else {
        return false;
    };
    if fmt != 1 {
        return true;
    }
    let (Some(inner), Some(offset)) = (be::u16_at(data, 2), be::u32_at(data, 4)) else {
        return false;
    };
    inner != extension
        && (!known(inner, positioning)
            || target(data, offset, |t| {
                subtable_body(t, inner, positioning, budget)
            }))
}

fn lookup(value: Lookup<'_>, positioning: bool, visited: &mut usize, budget: &mut Budget) -> bool {
    let extension = if positioning {
        gpos::EXTENSION
    } else {
        gsub::EXTENSION
    };
    let n = value.num_subtables();
    *visited = visited.saturating_add(n);
    if !budget.take(value.offsets.len().saturating_mul(2)) || *visited >= 0x4000 {
        return false;
    }
    let ty = value.lookup_type();
    if ty == extension {
        if n == 0 {
            return true;
        }
        if n == 1 {
            return match value.subtable_offset(0) {
                Some(0) => true,
                Some(off) => value
                    .data()
                    .get(usize::from(off)..)
                    .is_some_and(|d| extension_subtable(d, positioning, extension, budget)),
                None => false,
            };
        }
        let first = value.extension_type(0, extension);
        if (1..n).any(|i| value.extension_type(i, extension) != first) {
            return false;
        }
        if first == 0 {
            return (0..n).all(|i| match value.subtable_offset(i) {
                Some(0) => true,
                Some(off) => value
                    .data()
                    .get(usize::from(off)..)
                    .and_then(|d| be::u16_at(d, 0))
                    .is_some_and(|fmt| fmt != 1),
                None => false,
            });
        }
        return !known(first, positioning)
            || (0..n).all(|i| {
                value.subtable_data(i).is_some_and(|d| {
                    be::u32_at(d, 4).is_some_and(|off| {
                        target(d, off, |t| subtable_body(t, first, positioning, budget))
                    })
                })
            });
    }
    !known(ty, positioning)
        || (0..n).all(|i| match value.subtable_offset(i) {
            Some(0) => true,
            Some(off) => value
                .data()
                .get(usize::from(off)..)
                .is_some_and(|d| subtable_body(d, ty, positioning, budget)),
            None => false,
        })
}

pub(super) fn inspect(
    list: LookupList<'_>,
    positioning: bool,
    budget: &mut Budget,
    visited: &mut usize,
) -> bool {
    budget.take(list.offsets.len())
        && (0..list.len()).all(|i| match list.lookup(i) {
            Ok(Some(value)) => lookup(value, positioning, visited, budget),
            Ok(None) => true,
            Err(_) => false,
        })
}

fn marks(data: &[u8], ty: u16, wide: bool, mark_lig_ok: bool, budget: &mut Budget) -> bool {
    let (cw, w, count_at, marks_at, second_at) = if wide {
        (4, 3, 10, 12, 16)
    } else {
        (2, 2, 6, 8, 10)
    };
    let Some(count) = be::u16_at(data, count_at) else {
        return false;
    };
    uint(data, marks_at, cw).is_some_and(|off| {
        target(data, off, |m| {
            let Some(n) = uint(m, 0, w).and_then(|n| usize::try_from(n).ok()) else {
                return false;
            };
            let stride = w.saturating_add(2);
            let Some(rows) = be::slice_at(m, w, n.saturating_mul(stride)) else {
                return false;
            };
            budget.take(rows.len())
                && rows
                    .chunks_exact(stride)
                    .all(|r| uint(r, 2, w).is_some_and(|off| target(m, off, |d| anchor(d, budget))))
        })
    }) && uint(data, second_at, cw).is_some_and(|off| {
        if ty == gpos::MARK_LIG {
            off == 0 || mark_lig_ok
        } else {
            target(data, off, |t| {
                gpos::AnchorMatrix::new(t, count, if ty == gpos::MARK_BASE { w } else { 2 }, w)
                    .is_ok_and(|m| {
                        budget.take(
                            m.rows()
                                .saturating_mul(usize::from(count))
                                .saturating_mul(w),
                        )
                    })
            })
        }
    })
}

fn anchor(data: &[u8], budget: &mut Budget) -> bool {
    match gpos::Anchor::new(data) {
        Ok(gpos::Anchor::Format3 { .. }) => [6, 8].into_iter().all(|at| {
            be::u16_at(data, at).is_some_and(|off| {
                target(data, u32::from(off), |d| {
                    crate::device::Device::new(d).is_ok_and(|v| {
                        !matches!(v.delta_format(), 1..=3) || budget.take(v.data().len())
                    })
                })
            })
        }),
        Ok(_) | Err(ReadError::UnknownFormat(_)) => true,
        Err(_) => false,
    }
}
