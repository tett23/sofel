//! Traverse the LookupList before building shaping accelerators.
use super::super::{Lookup, LookupList, counted, uint};
use super::{
    children::{self, Budget, TableMemo},
    target,
};
use crate::{ReadError, be, gpos, gsub};

pub(super) enum Cost {
    Invalid,
    Unknown,
    Bytes(usize),
}

pub(super) fn coverage_cost(data: &[u8]) -> Cost {
    let Some(format) = be::u16_at(data, 0) else {
        return Cost::Invalid;
    };
    let (count_width, size) = match format {
        1 => (2usize, 2usize),
        2 => (2, 6),
        3 => (3, 3),
        4 => (3, 9),
        _ => return Cost::Unknown,
    };
    let Ok((_, records)) = counted(data, 2, count_width, size) else {
        return Cost::Invalid;
    };
    Cost::Bytes(records.len())
}

pub(super) fn coverage(data: &[u8], budget: &mut Budget) -> bool {
    match coverage_cost(data) {
        Cost::Invalid => false,
        Cost::Unknown => true,
        Cost::Bytes(n) => budget.take(n),
    }
}

pub(super) fn coverage_memo(data: &[u8], budget: &mut Budget, memo: &mut TableMemo) -> bool {
    let rel = memo.subslice_rel(data);
    if let Some(r) = rel
        && let Some(cost_plus_1) = memo.get(r, false)
    {
        return children::apply_cost(cost_plus_1, budget);
    }
    match coverage_cost(data) {
        Cost::Invalid => false,
        Cost::Unknown => {
            if let Some(r) = rel {
                memo.put(r, false, 0);
            }
            true
        }
        Cost::Bytes(n) => {
            if let Some(r) = rel
                && let Some(cost_plus_1) = u32::try_from(n).ok().and_then(|v| v.checked_add(1))
            {
                memo.put(r, false, cost_plus_1);
            }
            budget.take(n)
        }
    }
}

pub(super) fn class_bytes_cost(data: &[u8]) -> Cost {
    let Some(format) = be::u16_at(data, 0) else {
        return Cost::Invalid;
    };
    let (at, count_width, size) = match format {
        1 => {
            if data.len() < 4 {
                return Cost::Invalid;
            }
            (4usize, 2usize, 2usize)
        }
        2 => (2, 2, 6),
        3 => {
            if data.len() < 5 {
                return Cost::Invalid;
            }
            (5, 3, 3)
        }
        4 => (2, 3, 8),
        _ => return Cost::Unknown,
    };
    let Ok((_, records)) = counted(data, at, count_width, size) else {
        return Cost::Invalid;
    };
    Cost::Bytes(records.len())
}

pub(super) fn class_bytes_memo(data: &[u8], budget: &mut Budget, memo: &mut TableMemo) -> bool {
    let rel = memo.subslice_rel(data);
    if let Some(r) = rel
        && let Some(cost_plus_1) = memo.get(r, true)
    {
        return children::apply_cost(cost_plus_1, budget);
    }
    match class_bytes_cost(data) {
        Cost::Invalid => false,
        Cost::Unknown => {
            if let Some(r) = rel {
                memo.put(r, true, 0);
            }
            true
        }
        Cost::Bytes(n) => {
            if let Some(r) = rel
                && let Some(cost_plus_1) = u32::try_from(n).ok().and_then(|v| v.checked_add(1))
            {
                memo.put(r, true, cost_plus_1);
            }
            budget.take(n)
        }
    }
}

pub(super) fn class_bytes(data: &[u8], budget: &mut Budget) -> bool {
    match class_bytes_cost(data) {
        Cost::Invalid => false,
        Cost::Unknown => true,
        Cost::Bytes(n) => budget.take(n),
    }
}

fn known(ty: u16, positioning: bool) -> bool {
    (1..=if positioning { 9 } else { 8 }).contains(&ty)
}

fn subtable_body(
    data: &[u8],
    ty: u16,
    positioning: bool,
    budget: &mut Budget,
    memo: &mut TableMemo,
) -> bool {
    let Some(fmt) = be::u16_at(data, 0) else {
        return false;
    };
    let context = if positioning { (7, 8) } else { (5, 6) };
    let mut mark_lig_ok = false;

    if positioning {
        match ty {
            gpos::SINGLE => match fmt {
                1 | 3 => {
                    let cw = if fmt == 1 { 2usize } else { 4 };
                    let at = cw.saturating_add(4);
                    if data.len() < at {
                        return false;
                    }
                    let size = children::single_value_size(data, cw.saturating_add(2));
                    if data.len() < at.saturating_add(size) {
                        return false;
                    }
                    return children::single_coverage_budget(data, cw, size, budget);
                }
                2 | 4 => {
                    let (cw, nw) = if fmt == 2 { (2usize, 2usize) } else { (4, 3) };
                    let at = cw.saturating_add(4);
                    if data.len() < at {
                        return false;
                    }
                    let size = children::single_value_size(data, cw.saturating_add(2));
                    let Ok((_, values)) = counted(data, at, nw, size) else {
                        return false;
                    };
                    if !budget.take(values.len()) {
                        return false;
                    }
                }
                _ => return true,
            },
            gpos::PAIR => match fmt {
                1 | 3 => {
                    let (cw, w) = if fmt == 1 { (2usize, 2usize) } else { (4, 3) };
                    let at = cw.saturating_add(6);
                    if data.len() < at {
                        return false;
                    }
                    let f1 = children::single_value_size(data, cw.saturating_add(2));
                    let f2 = children::single_value_size(data, cw.saturating_add(4));
                    let Ok((_, offsets)) = counted(data, at, w, w) else {
                        return false;
                    };
                    let stride = w.saturating_add(f1).saturating_add(f2);
                    if !budget.take(offsets.len()) {
                        return false;
                    }
                    let ok = offsets.chunks_exact(w).all(|chunk| {
                        uint(chunk, 0, w).is_some_and(|off| {
                            target(data, off, |set_data| {
                                counted(set_data, 0, w, stride)
                                    .is_ok_and(|(_, recs)| budget.take(recs.len()))
                            })
                        })
                    });
                    if !ok {
                        return false;
                    }
                }
                2 | 4 => {
                    let cw = if fmt == 2 { 2usize } else { 4 };
                    let at = cw.saturating_mul(3).saturating_add(10);
                    if data.len() < at {
                        return false;
                    }
                    let f1 = children::single_value_size(data, cw.saturating_add(2));
                    let f2 = children::single_value_size(data, cw.saturating_add(4));
                    let counts = cw.saturating_mul(3).saturating_add(6);
                    let c1 = be::u16_at(data, counts).unwrap_or(0);
                    let c2 = be::u16_at(data, counts.saturating_add(2)).unwrap_or(0);
                    let len = usize::from(c1)
                        .saturating_mul(usize::from(c2))
                        .saturating_mul(f1.saturating_add(f2));
                    if be::slice_at(data, at, len).is_none() || !budget.take(len) {
                        return false;
                    }
                    let (w, offsets) = if fmt == 2 {
                        (2, [8, 10])
                    } else {
                        (4, [10, 14])
                    };
                    let ok = offsets.into_iter().all(|field| {
                        uint(data, field, w)
                            .is_some_and(|off| target(data, off, |d| class_bytes(d, budget)))
                    });
                    if !ok {
                        return false;
                    }
                }
                _ => return true,
            },
            gpos::CURSIVE => {
                let (cw, w) = match fmt {
                    1 => (2usize, 2usize),
                    2 => (4, 3),
                    _ => return true,
                };
                let at = cw.saturating_add(2);
                if data.len() < at {
                    return false;
                }
                let Ok((_, records)) = counted(data, at, w, w.saturating_mul(2)) else {
                    return false;
                };
                if !budget.take(records.len()) {
                    return false;
                }
            }
            gpos::MARK_BASE | gpos::MARK_LIG | gpos::MARK_MARK => {
                let (cw, w) = match fmt {
                    1 => (2usize, 2usize),
                    2 => (4, 3),
                    _ => return true,
                };
                let class_at = cw.saturating_mul(2).saturating_add(2);
                let header = class_at
                    .saturating_add(2)
                    .saturating_add(cw.saturating_mul(2));
                if data.len() < header {
                    return false;
                }
                if ty == gpos::MARK_LIG {
                    let classes = be::u16_at(data, class_at).unwrap_or(0);
                    let second_at = class_at.saturating_add(2).saturating_add(cw);
                    let lig_off = uint(data, second_at, cw).unwrap_or(0);
                    let mut lig_ok = true;
                    let lig_offsets = if lig_off != 0 {
                        be::tail_at(data, be::to_usize(lig_off))
                            .and_then(|d| counted(d, 0, w, w).ok().map(|(_, offs)| (d, offs)))
                    } else {
                        None
                    };
                    if let Some((lig_base, offs)) = lig_offsets {
                        mark_lig_ok = true;
                        lig_ok = budget.take(offs.len())
                            && offs.chunks_exact(w).all(|chunk| {
                                uint(chunk, 0, w).is_some_and(|off| {
                                    target(lig_base, off, |m| {
                                        gpos::AnchorMatrix::new(m, classes, 2, w).is_ok_and(|mat| {
                                            budget.take(
                                                mat.rows()
                                                    .saturating_mul(usize::from(mat.cols()))
                                                    .saturating_mul(w),
                                            )
                                        })
                                    })
                                })
                            });
                    } else if !budget.take(0) {
                        lig_ok = false;
                    }
                    if !lig_ok {
                        return false;
                    }
                }
            }
            gpos::CONTEXT => match children::context_body(data, fmt, budget, memo) {
                Some(false) => return false,
                Some(true) => {}
                None => return true,
            },
            gpos::CHAIN_CONTEXT => match children::chain_body(data, fmt, budget, memo) {
                Some(false) => return false,
                Some(true) => {}
                None => return true,
            },
            _ => return false,
        }
    } else {
        match ty {
            gsub::SINGLE => match fmt {
                1 | 3 => {
                    let (cw, dw) = if fmt == 1 { (2usize, 2usize) } else { (4, 3) };
                    if data.len() < cw.saturating_add(dw).saturating_add(2) {
                        return false;
                    }
                    return children::single_coverage_budget(data, cw, 0, budget);
                }
                2 | 4 => {
                    let (cw, gw) = if fmt == 2 { (2usize, 2usize) } else { (4, 3) };
                    let at = cw.saturating_add(2);
                    if data.len() < at {
                        return false;
                    }
                    let Ok((_, subs)) = counted(data, at, gw, gw) else {
                        return false;
                    };
                    if !budget.take(subs.len()) {
                        return false;
                    }
                }
                _ => return true,
            },
            gsub::MULTIPLE | gsub::ALTERNATE => {
                let (cw, gw) = match fmt {
                    1 => (2usize, 2usize),
                    2 => (4, 3),
                    _ => return true,
                };
                let at = cw.saturating_add(2);
                if data.len() < at {
                    return false;
                }
                let Ok((_, offsets)) = counted(data, at, gw, gw) else {
                    return false;
                };
                if !budget.take(offsets.len()) {
                    return false;
                }
                let ok = offsets.chunks_exact(gw).all(|chunk| {
                    uint(chunk, 0, gw).is_some_and(|off| {
                        target(data, off, |seq| {
                            counted(seq, 0, 2, gw).is_ok_and(|(_, g)| budget.take(g.len()))
                        })
                    })
                });
                if !ok {
                    return false;
                }
            }
            gsub::LIGATURE => {
                let (cw, gw) = match fmt {
                    1 => (2usize, 2usize),
                    2 => (4, 3),
                    _ => return true,
                };
                let at = cw.saturating_add(2);
                if data.len() < at {
                    return false;
                }
                let Ok((_, offsets)) = counted(data, at, gw, gw) else {
                    return false;
                };
                let ok = children::visit_sets(data, offsets, gw, gw, budget, |l, b| {
                    children::ligature_components_len(l, gw).is_some_and(|n| b.take(n))
                });
                if !ok {
                    return false;
                }
            }
            gsub::CONTEXT => match children::context_body(data, fmt, budget, memo) {
                Some(false) => return false,
                Some(true) => {}
                None => return true,
            },
            gsub::CHAIN_CONTEXT => match children::chain_body(data, fmt, budget, memo) {
                Some(false) => return false,
                Some(true) => {}
                None => return true,
            },
            gsub::REVERSE_CHAIN_SINGLE => {
                let (cw, gw) = match fmt {
                    1 => (2usize, 2usize),
                    2 => (4, 3),
                    _ => return true,
                };
                let at = cw.saturating_add(2);
                if data.len() < at {
                    return false;
                }
                let Ok((_, backtrack)) = counted(data, at, 2, gw) else {
                    return false;
                };
                let at = at.saturating_add(2).saturating_add(backtrack.len());
                let Ok((_, lookahead)) = counted(data, at, 2, gw) else {
                    return false;
                };
                let at = at.saturating_add(2).saturating_add(lookahead.len());
                let Ok((_, subs)) = counted(data, at, gw, gw) else {
                    return false;
                };
                let ok = children::covers(data, backtrack, gw, budget, memo)
                    && children::covers(data, lookahead, gw, budget, memo)
                    && budget.take(subs.len());
                if !ok {
                    return false;
                }
            }
            _ => return false,
        }
    }

    if (ty == context.0 || ty == context.1) && matches!(fmt, 3 | 6) {
        return true;
    }
    let wide = match (positioning, ty) {
        (false, 1) | (true, 1 | 2) => fmt >= 3,
        (_, t) if t == context.0 || t == context.1 => fmt >= 4,
        _ => fmt == 2,
    };
    let width: usize = if wide { 4 } else { 2 };
    let is_context =
        ty == context.0 || ty == context.1 || (!positioning && ty == gsub::REVERSE_CHAIN_SINGLE);
    if is_context {
        let mut reference =
            |field: usize, check: fn(&[u8], &mut Budget, &mut TableMemo) -> bool| {
                uint(data, field, width)
                    .is_some_and(|off| target(data, off, |d| check(d, budget, memo)))
            };
        if !reference(2, coverage_memo) {
            return false;
        }
        if matches!(fmt, 2 | 5) && (ty == context.0 || ty == context.1) {
            let count = if ty == context.0 { 1 } else { 3 };
            return (1usize..=count).all(|i| {
                reference(
                    2usize.saturating_add(i.saturating_mul(width)),
                    class_bytes_memo,
                )
            });
        }
        return true;
    }
    let mut reference = |field: usize, check: fn(&[u8], &mut Budget) -> bool| {
        uint(data, field, width).is_some_and(|off| target(data, off, |d| check(d, budget)))
    };
    if !reference(2, coverage) {
        return false;
    }
    if positioning && matches!(ty, 4..=6) {
        return reference(2usize.saturating_add(width), coverage)
            && marks(data, ty, wide, mark_lig_ok, budget);
    }
    true
}

fn extension_subtable(
    data: &[u8],
    positioning: bool,
    extension: u16,
    budget: &mut Budget,
    memo: &mut TableMemo,
) -> bool {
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
                subtable_body(t, inner, positioning, budget, memo)
            }))
}

fn lookup(
    value: Lookup<'_>,
    positioning: bool,
    visited: &mut usize,
    budget: &mut Budget,
    memo: &mut TableMemo,
) -> bool {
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
                    .is_some_and(|d| extension_subtable(d, positioning, extension, budget, memo)),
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
                        target(d, off, |t| {
                            subtable_body(t, first, positioning, budget, memo)
                        })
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
                .is_some_and(|d| subtable_body(d, ty, positioning, budget, memo)),
            None => false,
        })
}

pub(super) fn inspect(
    list: LookupList<'_>,
    positioning: bool,
    budget: &mut Budget,
    visited: &mut usize,
    memo: &mut TableMemo,
) -> bool {
    budget.take(list.offsets.len())
        && (0..list.len()).all(|i| match list.lookup(i) {
            Ok(Some(value)) => lookup(value, positioning, visited, budget, memo),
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
