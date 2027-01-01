//! Traverse the LookupList before building shaping accelerators.
use super::super::{Lookup, LookupList, counted, lookup_flag, uint};
use super::{
    children::{self, Budget},
    target,
};
use crate::{be, gpos, gsub};

pub(super) enum Cost {
    Invalid,
    Unknown,
    Bytes(usize),
}

#[inline(always)]
pub(super) fn coverage_cost(data: &[u8]) -> Cost {
    let Some(&[f0, f1]) = data.first_chunk::<2>() else {
        return Cost::Invalid;
    };
    let format = u16::from_be_bytes([f0, f1]);
    match format {
        1 | 2 => {
            let Some(&[_, _, c0, c1]) = data.first_chunk::<4>() else {
                return Cost::Invalid;
            };
            let n = usize::from(u16::from_be_bytes([c0, c1]));
            let stride = if format == 1 { 2usize } else { 6 };
            let len = n.saturating_mul(stride);
            if data.len().saturating_sub(4) < len {
                Cost::Invalid
            } else {
                Cost::Bytes(len)
            }
        }
        3 | 4 => {
            let size = if format == 3 { 3 } else { 9 };
            let Ok((_, records)) = counted(data, 2, 3, size) else {
                return Cost::Invalid;
            };
            Cost::Bytes(records.len())
        }
        _ => Cost::Unknown,
    }
}

#[inline(always)]
pub(super) fn coverage(data: &[u8], budget: &mut Budget) -> bool {
    match coverage_cost(data) {
        Cost::Invalid => false,
        Cost::Unknown => true,
        Cost::Bytes(n) => budget.take(n),
    }
}

#[inline(always)]
pub(super) fn class_bytes_cost(data: &[u8]) -> Cost {
    let Some(&[f0, f1]) = data.first_chunk::<2>() else {
        return Cost::Invalid;
    };
    let format = u16::from_be_bytes([f0, f1]);
    match format {
        1 => {
            let Some(&[_, _, _, _, c0, c1]) = data.first_chunk::<6>() else {
                return Cost::Invalid;
            };
            let n = usize::from(u16::from_be_bytes([c0, c1]));
            let len = n.saturating_mul(2);
            if data.len().saturating_sub(6) < len {
                Cost::Invalid
            } else {
                Cost::Bytes(len)
            }
        }
        2 => {
            let Some(&[_, _, c0, c1]) = data.first_chunk::<4>() else {
                return Cost::Invalid;
            };
            let n = usize::from(u16::from_be_bytes([c0, c1]));
            let len = n.saturating_mul(6);
            if data.len().saturating_sub(4) < len {
                Cost::Invalid
            } else {
                Cost::Bytes(len)
            }
        }
        3 | 4 => {
            let (at, size) = if format == 3 {
                if data.len() < 5 {
                    return Cost::Invalid;
                }
                (5usize, 3usize)
            } else {
                (2, 8)
            };
            let Ok((_, records)) = counted(data, at, 3, size) else {
                return Cost::Invalid;
            };
            Cost::Bytes(records.len())
        }
        _ => Cost::Unknown,
    }
}

#[inline(always)]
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

fn subtable_body(data: &[u8], ty: u16, positioning: bool, budget: &mut Budget) -> bool {
    let Some(&[f0, f1]) = data.first_chunk::<2>() else {
        return false;
    };
    let fmt = u16::from_be_bytes([f0, f1]);
    let context = if positioning { (7, 8) } else { (5, 6) };
    let mut mark_lig_ok = false;

    if positioning {
        match ty {
            gpos::SINGLE => match fmt {
                1 => {
                    let Some(hdr) = data.first_chunk::<6>() else {
                        return false;
                    };
                    let size =
                        crate::gpos::ValueFormat(u16::from_be_bytes([hdr[4], hdr[5]])).size();
                    if data.len() < 6usize.saturating_add(size) {
                        return false;
                    }
                    return children::single_coverage_budget(data, 2, size, budget);
                }
                3 => {
                    let at = 8usize;
                    if data.len() < at {
                        return false;
                    }
                    let size = children::single_value_size(data, 6);
                    if data.len() < at.saturating_add(size) {
                        return false;
                    }
                    return children::single_coverage_budget(data, 4, size, budget);
                }
                2 => {
                    let Some(hdr) = data.first_chunk::<8>() else {
                        return false;
                    };
                    let size =
                        crate::gpos::ValueFormat(u16::from_be_bytes([hdr[4], hdr[5]])).size();
                    let len =
                        usize::from(u16::from_be_bytes([hdr[6], hdr[7]])).saturating_mul(size);
                    if data.len().saturating_sub(8) < len || !budget.take(len) {
                        return false;
                    }
                }
                4 => {
                    let at = 8usize;
                    if data.len() < at {
                        return false;
                    }
                    let size = children::single_value_size(data, 6);
                    let Ok((_, values)) = counted(data, at, 3, size) else {
                        return false;
                    };
                    if !budget.take(values.len()) {
                        return false;
                    }
                }
                _ => return true,
            },
            gpos::PAIR => match fmt {
                1 => {
                    if data.len() < 8 {
                        return false;
                    }
                    let f1 = children::single_value_size(data, 4);
                    let f2 = children::single_value_size(data, 6);
                    let Some(&[c0, c1]) = data.get(8..).and_then(|s| s.first_chunk::<2>()) else {
                        return false;
                    };
                    let off_len = usize::from(u16::from_be_bytes([c0, c1])).saturating_mul(2);
                    let Some(offsets) = data.get(10..10usize.saturating_add(off_len)) else {
                        return false;
                    };
                    let stride = 2usize.saturating_add(f1).saturating_add(f2);
                    if !budget.take(off_len) {
                        return false;
                    }
                    let mut total = 0usize;
                    for &[a, b] in offsets.as_chunks::<2>().0 {
                        let off = u16::from_be_bytes([a, b]);
                        if off == 0 {
                            continue;
                        }
                        let Some(set_data) = data.get(usize::from(off)..) else {
                            budget.take(total);
                            return false;
                        };
                        let Some(&[sc0, sc1]) = set_data.first_chunk::<2>() else {
                            budget.take(total);
                            return false;
                        };
                        let len =
                            usize::from(u16::from_be_bytes([sc0, sc1])).saturating_mul(stride);
                        if set_data.len().saturating_sub(2) < len {
                            budget.take(total);
                            return false;
                        }
                        total = total.saturating_add(len);
                    }
                    if !budget.take(total) {
                        return false;
                    }
                }
                3 => {
                    let at = 10usize;
                    if data.len() < at {
                        return false;
                    }
                    let f1 = children::single_value_size(data, 6);
                    let f2 = children::single_value_size(data, 8);
                    let Ok((_, offsets)) = counted(data, at, 3, 3) else {
                        return false;
                    };
                    let stride = 3usize.saturating_add(f1).saturating_add(f2);
                    if !budget.take(offsets.len()) {
                        return false;
                    }
                    let ok = offsets.as_chunks::<3>().0.iter().all(|chunk| {
                        let off = be::u24(*chunk);
                        target(data, off, |set_data| {
                            counted(set_data, 0, 3, stride)
                                .is_ok_and(|(_, recs)| budget.take(recs.len()))
                        })
                    });
                    if !ok {
                        return false;
                    }
                }
                2 => {
                    let Some(hdr) = data.first_chunk::<16>() else {
                        return false;
                    };
                    let f1 = crate::gpos::ValueFormat(u16::from_be_bytes([hdr[4], hdr[5]])).size();
                    let f2 = crate::gpos::ValueFormat(u16::from_be_bytes([hdr[6], hdr[7]])).size();
                    let c1 = u16::from_be_bytes([hdr[12], hdr[13]]);
                    let c2 = u16::from_be_bytes([hdr[14], hdr[15]]);
                    let len = usize::from(c1)
                        .saturating_mul(usize::from(c2))
                        .saturating_mul(f1.saturating_add(f2));
                    if data.len().saturating_sub(16) < len || !budget.take(len) {
                        return false;
                    }
                    let cd1 = u16::from_be_bytes([hdr[8], hdr[9]]);
                    let cd2 = u16::from_be_bytes([hdr[10], hdr[11]]);
                    for off in [cd1, cd2] {
                        if off != 0 {
                            let Some(d) = data.get(usize::from(off)..) else {
                                return false;
                            };
                            if !class_bytes(d, budget) {
                                return false;
                            }
                        }
                    }
                }
                4 => {
                    let at = 22usize;
                    if data.len() < at {
                        return false;
                    }
                    let f1 = children::single_value_size(data, 6);
                    let f2 = children::single_value_size(data, 8);
                    let counts = 18usize;
                    let c1 = be::u16_at(data, counts).unwrap_or(0);
                    let c2 = be::u16_at(data, counts.saturating_add(2)).unwrap_or(0);
                    let len = usize::from(c1)
                        .saturating_mul(usize::from(c2))
                        .saturating_mul(f1.saturating_add(f2));
                    if be::slice_at(data, at, len).is_none() || !budget.take(len) {
                        return false;
                    }
                    let ok = [10usize, 14].into_iter().all(|field| {
                        uint(data, field, 4)
                            .is_some_and(|off| target(data, off, |d| class_bytes(d, budget)))
                    });
                    if !ok {
                        return false;
                    }
                }
                _ => return true,
            },
            gpos::CURSIVE => match fmt {
                1 => {
                    let Some(hdr) = data.first_chunk::<6>() else {
                        return false;
                    };
                    let len = usize::from(u16::from_be_bytes([hdr[4], hdr[5]])).saturating_mul(4);
                    if data.len().saturating_sub(6) < len || !budget.take(len) {
                        return false;
                    }
                }
                2 => {
                    if data.len() < 6 {
                        return false;
                    }
                    let Ok((_, records)) = counted(data, 6, 3, 6) else {
                        return false;
                    };
                    if !budget.take(records.len()) {
                        return false;
                    }
                }
                _ => return true,
            },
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
            gpos::CONTEXT => match children::context_body(data, fmt, budget) {
                Some(false) => return false,
                Some(true) => {}
                None => return true,
            },
            gpos::CHAIN_CONTEXT => match children::chain_body(data, fmt, budget) {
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
                2 => {
                    let Some(&[_, _, _, _, c0, c1]) = data.first_chunk::<6>() else {
                        return false;
                    };
                    let len = usize::from(u16::from_be_bytes([c0, c1])).saturating_mul(2);
                    if data.len().saturating_sub(6) < len || !budget.take(len) {
                        return false;
                    }
                }
                4 => {
                    if data.len() < 6 {
                        return false;
                    }
                    let Ok((_, subs)) = counted(data, 6, 3, 3) else {
                        return false;
                    };
                    if !budget.take(subs.len()) {
                        return false;
                    }
                }
                _ => return true,
            },
            gsub::MULTIPLE | gsub::ALTERNATE => match fmt {
                1 => {
                    let Some(&[_, _, _, _, c0, c1]) = data.first_chunk::<6>() else {
                        return false;
                    };
                    let off_len = usize::from(u16::from_be_bytes([c0, c1])).saturating_mul(2);
                    let Some(offsets) = data.get(6..6usize.saturating_add(off_len)) else {
                        return false;
                    };
                    if !budget.take(off_len) {
                        return false;
                    }
                    let mut total = 0usize;
                    for &[a, b] in offsets.as_chunks::<2>().0 {
                        let off = u16::from_be_bytes([a, b]);
                        if off == 0 {
                            continue;
                        }
                        let Some(seq) = data.get(usize::from(off)..) else {
                            budget.take(total);
                            return false;
                        };
                        let Some(&[sc0, sc1]) = seq.first_chunk::<2>() else {
                            budget.take(total);
                            return false;
                        };
                        let len = usize::from(u16::from_be_bytes([sc0, sc1])).saturating_mul(2);
                        if seq.len().saturating_sub(2) < len {
                            budget.take(total);
                            return false;
                        }
                        total = total.saturating_add(len);
                    }
                    if !budget.take(total) {
                        return false;
                    }
                }
                2 => {
                    if data.len() < 6 {
                        return false;
                    }
                    let Ok((_, offsets)) = counted(data, 6, 3, 3) else {
                        return false;
                    };
                    if !budget.take(offsets.len()) {
                        return false;
                    }
                    let ok = offsets.as_chunks::<3>().0.iter().all(|chunk| {
                        let off = be::u24(*chunk);
                        target(data, off, |seq| {
                            counted(seq, 0, 2, 3).is_ok_and(|(_, g)| budget.take(g.len()))
                        })
                    });
                    if !ok {
                        return false;
                    }
                }
                _ => return true,
            },
            gsub::LIGATURE => match fmt {
                1 => {
                    let Some(&[_, _, _, _, c0, c1]) = data.first_chunk::<6>() else {
                        return false;
                    };
                    let off_len = usize::from(u16::from_be_bytes([c0, c1])).saturating_mul(2);
                    let Some(offsets) = data.get(6..6usize.saturating_add(off_len)) else {
                        return false;
                    };
                    if !budget.take(off_len) {
                        return false;
                    }
                    let mut total = 0usize;
                    for &[a, b] in offsets.as_chunks::<2>().0 {
                        let off = u16::from_be_bytes([a, b]);
                        if off == 0 {
                            continue;
                        }
                        let Some(set_data) = data.get(usize::from(off)..) else {
                            budget.take(total);
                            return false;
                        };
                        let Some(&[rc0, rc1]) = set_data.first_chunk::<2>() else {
                            budget.take(total);
                            return false;
                        };
                        let r_len = usize::from(u16::from_be_bytes([rc0, rc1])).saturating_mul(2);
                        let Some(rule_offsets) = set_data.get(2..2usize.saturating_add(r_len))
                        else {
                            budget.take(total);
                            return false;
                        };
                        total = total.saturating_add(r_len);
                        for &[ra, rb] in rule_offsets.as_chunks::<2>().0 {
                            let r_off = u16::from_be_bytes([ra, rb]);
                            if r_off == 0 {
                                continue;
                            }
                            let Some(lig) = set_data.get(usize::from(r_off)..) else {
                                budget.take(total);
                                return false;
                            };
                            let Some(&[_, _, cc0, cc1]) = lig.first_chunk::<4>() else {
                                budget.take(total);
                                return false;
                            };
                            let comp_bytes =
                                usize::from(u16::from_be_bytes([cc0, cc1]).saturating_sub(1))
                                    .saturating_mul(2);
                            if lig.len().saturating_sub(4) < comp_bytes {
                                budget.take(total);
                                return false;
                            }
                            total = total.saturating_add(comp_bytes);
                        }
                    }
                    if !budget.take(total) {
                        return false;
                    }
                }
                2 => {
                    if data.len() < 6 {
                        return false;
                    }
                    let Ok((_, offsets)) = counted(data, 6, 3, 3) else {
                        return false;
                    };
                    let ok = children::visit_sets(data, offsets, 3, 3, budget, |l, b| {
                        children::ligature_components_len(l, 3).is_some_and(|n| b.take(n))
                    });
                    if !ok {
                        return false;
                    }
                }
                _ => return true,
            },
            gsub::CONTEXT => match children::context_body(data, fmt, budget) {
                Some(false) => return false,
                Some(true) => {}
                None => return true,
            },
            gsub::CHAIN_CONTEXT => match children::chain_body(data, fmt, budget) {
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
                let ok = children::covers(data, backtrack, gw, budget)
                    && children::covers(data, lookahead, gw, budget)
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
    if !wide {
        let Some(&[_, _, c0, c1]) = data.first_chunk::<4>() else {
            return false;
        };
        let cov_off = u16::from_be_bytes([c0, c1]);
        if cov_off != 0 {
            let Some(d) = data.get(usize::from(cov_off)..) else {
                return false;
            };
            if !coverage(d, budget) {
                return false;
            }
        }
        if (ty == context.0 || ty == context.1) && fmt == 2 {
            let count = if ty == context.0 { 1 } else { 3 };
            return (1usize..=count).all(|i| {
                be::u16_at(data, 2usize.saturating_add(i.saturating_mul(2)))
                    .is_some_and(|off| target(data, u32::from(off), |d| class_bytes(d, budget)))
            });
        }
        if positioning && matches!(ty, 4..=6) {
            let Some(&[_, _, _, _, c2, c3]) = data.first_chunk::<6>() else {
                return false;
            };
            let cov2_off = u16::from_be_bytes([c2, c3]);
            if cov2_off != 0 {
                let Some(d) = data.get(usize::from(cov2_off)..) else {
                    return false;
                };
                if !coverage(d, budget) {
                    return false;
                }
            }
            return marks(data, ty, false, mark_lig_ok, budget);
        }
        return true;
    }
    let mut reference = |field: usize, check: fn(&[u8], &mut Budget) -> bool| {
        uint(data, field, width).is_some_and(|off| target(data, off, |d| check(d, budget)))
    };
    if !reference(2, coverage) {
        return false;
    }
    if (ty == context.0 || ty == context.1) && matches!(fmt, 2 | 5) {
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

fn lookup_bytes(data: &[u8], positioning: bool, visited: &mut usize, budget: &mut Budget) -> bool {
    let Some(&[t0, t1, f0, f1, c0, c1]) = data.first_chunk::<6>() else {
        return false;
    };
    let ty = u16::from_be_bytes([t0, t1]);
    let flag = u16::from_be_bytes([f0, f1]);
    let n = usize::from(u16::from_be_bytes([c0, c1]));
    let offsets_len = n.saturating_mul(2);
    let mark_extra = if flag & lookup_flag::USE_MARK_FILTERING_SET != 0 {
        2usize
    } else {
        0
    };
    let Some(offsets) = data
        .len()
        .checked_sub(
            6usize
                .saturating_add(offsets_len)
                .saturating_add(mark_extra),
        )
        .and(data.get(6..6usize.saturating_add(offsets_len)))
    else {
        return false;
    };
    let extension = if positioning {
        gpos::EXTENSION
    } else {
        gsub::EXTENSION
    };
    *visited = visited.saturating_add(n);
    if !budget.take(offsets_len.saturating_mul(2)) || *visited >= 0x4000 {
        return false;
    }
    let chunks = offsets.as_chunks::<2>().0;
    if ty == extension {
        if n == 0 {
            return true;
        }
        let saved = *budget;
        let mut first: Option<u16> = None;
        let mut known_first = false;
        type ExtHeader<'a> = (u16, Option<(&'a [u8], u32)>);
        let header_type = |b: [u8; 2]| -> Option<ExtHeader<'_>> {
            let off = u16::from_be_bytes(b);
            if off == 0 {
                return Some((0, None));
            }
            let d = data.get(usize::from(off)..)?;
            if let Some(&[f0, f1, t0, t1, o0, o1, o2, o3]) = d.first_chunk::<8>() {
                if [f0, f1] != [0, 1] {
                    return Some((0, None));
                }
                let inner = u16::from_be_bytes([t0, t1]);
                if inner == 0 || inner == extension {
                    return None;
                }
                let inner_off = u32::from_be_bytes([o0, o1, o2, o3]);
                return Some((inner, Some((d, inner_off))));
            }
            let fmt = be::u16_at(d, 0)?;
            if fmt != 1 { Some((0, None)) } else { None }
        };
        for (i, &b) in chunks.iter().enumerate() {
            let Some((cur, body)) = header_type(b) else {
                *budget = saved;
                return false;
            };
            match first {
                None => {
                    first = Some(cur);
                    known_first = cur != 0 && known(cur, positioning);
                }
                Some(f) if cur != f => {
                    *budget = saved;
                    return false;
                }
                _ => {}
            }
            if known_first
                && let Some((d, inner_off)) = body
                && !target(d, inner_off, |t| subtable_body(t, cur, positioning, budget))
            {
                let rest = chunks.get(i.saturating_add(1)..).unwrap_or(&[]);
                if rest
                    .iter()
                    .any(|&rb| header_type(rb).is_none_or(|(rc, _)| Some(rc) != first))
                {
                    *budget = saved;
                }
                return false;
            }
        }
        return true;
    }
    !known(ty, positioning)
        || chunks.iter().all(|&b| {
            let off = u16::from_be_bytes(b);
            off == 0
                || data
                    .get(usize::from(off)..)
                    .is_some_and(|d| subtable_body(d, ty, positioning, budget))
        })
}

fn lookup(value: Lookup<'_>, positioning: bool, visited: &mut usize, budget: &mut Budget) -> bool {
    lookup_bytes(value.data(), positioning, visited, budget)
}

pub(super) fn inspect(
    list: LookupList<'_>,
    positioning: bool,
    budget: &mut Budget,
    visited: &mut usize,
) -> bool {
    if !budget.take(list.offsets.len()) {
        return false;
    }
    if !list.is_wide() {
        return list.offsets.as_chunks::<2>().0.iter().all(|&[a, b]| {
            let off = u16::from_be_bytes([a, b]);
            off == 0
                || list
                    .data()
                    .get(usize::from(off)..)
                    .is_some_and(|d| lookup_bytes(d, positioning, visited, budget))
        });
    }
    (0..list.len()).all(|i| match list.lookup(i) {
        Ok(Some(value)) => lookup(value, positioning, visited, budget),
        Ok(None) => true,
        Err(_) => false,
    })
}

fn marks_fmt1(
    data: &[u8],
    ty: u16,
    hdr: &[u8; 12],
    mark_lig_ok: bool,
    budget: &mut Budget,
) -> bool {
    let count = u16::from_be_bytes([hdr[6], hdr[7]]);
    let marks_off = u16::from_be_bytes([hdr[8], hdr[9]]);
    let second_off = u16::from_be_bytes([hdr[10], hdr[11]]);
    if marks_off != 0 {
        let Some(m) = data.get(usize::from(marks_off)..) else {
            return false;
        };
        let Some(&[mc0, mc1]) = m.first_chunk::<2>() else {
            return false;
        };
        let rows_len = usize::from(u16::from_be_bytes([mc0, mc1])).saturating_mul(4);
        let Some(rows) = m.get(2..2usize.saturating_add(rows_len)) else {
            return false;
        };
        if !budget.take(rows.len()) {
            return false;
        }
        for &[_, _, a0, a1] in rows.as_chunks::<4>().0 {
            let off = u16::from_be_bytes([a0, a1]);
            if off != 0 {
                let Some(d) = m.get(usize::from(off)..) else {
                    return false;
                };
                let Some(&[f0, f1]) = d.first_chunk::<2>() else {
                    return false;
                };
                match u16::from_be_bytes([f0, f1]) {
                    1 if d.len() < 6 => return false,
                    2 if d.len() < 8 => return false,
                    3 if !anchor_fmt3(d, budget) => return false,
                    _ => {}
                }
            }
        }
    }
    if ty == gpos::MARK_LIG {
        return second_off == 0 || mark_lig_ok;
    }
    if second_off != 0 {
        let Some(t) = data.get(usize::from(second_off)..) else {
            return false;
        };
        let Some(&[rc0, rc1]) = t.first_chunk::<2>() else {
            return false;
        };
        let len = usize::from(u16::from_be_bytes([rc0, rc1]))
            .saturating_mul(usize::from(count))
            .saturating_mul(2);
        if t.len().saturating_sub(2) < len || !budget.take(len) {
            return false;
        }
    }
    true
}

fn marks(data: &[u8], ty: u16, wide: bool, mark_lig_ok: bool, budget: &mut Budget) -> bool {
    if !wide {
        let Some(hdr) = data.first_chunk::<12>() else {
            return false;
        };
        return marks_fmt1(data, ty, hdr, mark_lig_ok, budget);
    }
    let (cw, w, count_at, marks_at, second_at) = (4, 3, 10, 12, 16);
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

#[cold]
#[inline(never)]
fn anchor_fmt3(data: &[u8], budget: &mut Budget) -> bool {
    let Some(hdr) = data.first_chunk::<10>() else {
        return false;
    };
    let check_dev = |off: u16, budget: &mut Budget| {
        off == 0
            || data.get(usize::from(off)..).is_some_and(|d| {
                crate::device::Device::new(d).is_ok_and(|v| {
                    !matches!(v.delta_format(), 1..=3) || budget.take(v.data().len())
                })
            })
    };
    check_dev(u16::from_be_bytes([hdr[6], hdr[7]]), budget)
        && check_dev(u16::from_be_bytes([hdr[8], hdr[9]]), budget)
}

#[inline(always)]
fn anchor(data: &[u8], budget: &mut Budget) -> bool {
    let Some(&[f0, f1]) = data.first_chunk::<2>() else {
        return false;
    };
    match u16::from_be_bytes([f0, f1]) {
        1 => data.len() >= 6,
        2 => data.len() >= 8,
        3 => anchor_fmt3(data, budget),
        _ => true,
    }
}
