//! Traverse the LookupList before building shaping accelerators.
use super::super::{Lookup, LookupList, counted, lookup_flag, uint};
use super::{
    children::{self, Budget, take_rem},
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
    if let Some(&[f0, f1, c0, c1]) = data.first_chunk::<4>() {
        let format = u16::from_be_bytes([f0, f1]);
        return match format {
            1 | 2 => {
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
        };
    }
    let Some(&[f0, f1]) = data.first_chunk::<2>() else {
        return Cost::Invalid;
    };
    let format = u16::from_be_bytes([f0, f1]);
    if (1..=4).contains(&format) {
        Cost::Invalid
    } else {
        Cost::Unknown
    }
}

#[inline(always)]
pub(super) fn coverage_rem(data: &[u8], rem: &mut usize) -> bool {
    match coverage_cost(data) {
        Cost::Invalid => false,
        Cost::Unknown => true,
        Cost::Bytes(n) => take_rem(rem, n),
    }
}

#[inline(always)]
pub(super) fn class_bytes_cost(data: &[u8]) -> Cost {
    if let Some(&[f0, f1, a2, a3, b4, b5]) = data.first_chunk::<6>() {
        let format = u16::from_be_bytes([f0, f1]);
        return match format {
            1 => {
                let len = usize::from(u16::from_be_bytes([b4, b5])).saturating_mul(2);
                if data.len().saturating_sub(6) < len {
                    Cost::Invalid
                } else {
                    Cost::Bytes(len)
                }
            }
            2 => {
                let len = usize::from(u16::from_be_bytes([a2, a3])).saturating_mul(6);
                if data.len().saturating_sub(4) < len {
                    Cost::Invalid
                } else {
                    Cost::Bytes(len)
                }
            }
            3 | 4 => {
                let (at, size) = if format == 3 {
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
        };
    }
    let Some(&[f0, f1]) = data.first_chunk::<2>() else {
        return Cost::Invalid;
    };
    match u16::from_be_bytes([f0, f1]) {
        2 => {
            let Some(&[_, _, c0, c1]) = data.first_chunk::<4>() else {
                return Cost::Invalid;
            };
            let len = usize::from(u16::from_be_bytes([c0, c1])).saturating_mul(6);
            if data.len().saturating_sub(4) < len {
                Cost::Invalid
            } else {
                Cost::Bytes(len)
            }
        }
        4 => {
            let Ok((_, records)) = counted(data, 2, 3, 8) else {
                return Cost::Invalid;
            };
            Cost::Bytes(records.len())
        }
        1 | 3 => Cost::Invalid,
        _ => Cost::Unknown,
    }
}

#[inline(always)]
pub(super) fn class_bytes_rem(data: &[u8], rem: &mut usize) -> bool {
    match class_bytes_cost(data) {
        Cost::Invalid => false,
        Cost::Unknown => true,
        Cost::Bytes(n) => take_rem(rem, n),
    }
}

fn known(ty: u16, positioning: bool) -> bool {
    (1..=if positioning { 9 } else { 8 }).contains(&ty)
}

#[inline(always)]
fn subtable_body_const<const POSITIONING: bool, const TY: u16>(
    data: &[u8],
    rem: &mut usize,
) -> bool {
    let Some(&[f0, f1]) = data.first_chunk::<2>() else {
        return false;
    };
    let fmt = u16::from_be_bytes([f0, f1]);
    let context = if POSITIONING { (7, 8) } else { (5, 6) };
    let mut mark_lig_ok = false;

    if POSITIONING {
        match TY {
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
                    return children::single_coverage_budget(data, 2, size, rem);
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
                    return children::single_coverage_budget(data, 4, size, rem);
                }
                2 => {
                    let Some(hdr) = data.first_chunk::<8>() else {
                        return false;
                    };
                    let size =
                        crate::gpos::ValueFormat(u16::from_be_bytes([hdr[4], hdr[5]])).size();
                    let len =
                        usize::from(u16::from_be_bytes([hdr[6], hdr[7]])).saturating_mul(size);
                    if data.len().saturating_sub(8) < len || !take_rem(rem, len) {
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
                    if !take_rem(rem, values.len()) {
                        return false;
                    }
                }
                _ => return true,
            },
            gpos::PAIR => match fmt {
                1 => {
                    let Some((hdr, rest)) = data.split_first_chunk::<10>() else {
                        return false;
                    };
                    let f1 = crate::gpos::ValueFormat(u16::from_be_bytes([hdr[4], hdr[5]])).size();
                    let f2 = crate::gpos::ValueFormat(u16::from_be_bytes([hdr[6], hdr[7]])).size();
                    let off_len =
                        usize::from(u16::from_be_bytes([hdr[8], hdr[9]])).saturating_mul(2);
                    let Some(offsets) = rest.get(..off_len) else {
                        return false;
                    };
                    let stride = 2usize.saturating_add(f1).saturating_add(f2);
                    if !take_rem(rem, off_len) {
                        return false;
                    }
                    let mut total = 0usize;
                    for &[a, b] in offsets.as_chunks::<2>().0 {
                        let off = u16::from_be_bytes([a, b]);
                        if off == 0 {
                            continue;
                        }
                        let Some(set_data) = data.get(usize::from(off)..) else {
                            take_rem(rem, total);
                            return false;
                        };
                        let Some((&[sc0, sc1], set_rest)) = set_data.split_first_chunk::<2>()
                        else {
                            take_rem(rem, total);
                            return false;
                        };
                        let len =
                            usize::from(u16::from_be_bytes([sc0, sc1])).saturating_mul(stride);
                        if set_rest.len() < len {
                            take_rem(rem, total);
                            return false;
                        }
                        total = total.saturating_add(len);
                    }
                    if !take_rem(rem, total) {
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
                    if !take_rem(rem, offsets.len()) {
                        return false;
                    }
                    let ok = offsets.as_chunks::<3>().0.iter().all(|chunk| {
                        let off = be::u24(*chunk);
                        target(data, off, |set_data| {
                            counted(set_data, 0, 3, stride)
                                .is_ok_and(|(_, recs)| take_rem(rem, recs.len()))
                        })
                    });
                    if !ok {
                        return false;
                    }
                }
                2 => {
                    let Some((hdr, rest)) = data.split_first_chunk::<16>() else {
                        return false;
                    };
                    let f1 = crate::gpos::ValueFormat(u16::from_be_bytes([hdr[4], hdr[5]])).size();
                    let f2 = crate::gpos::ValueFormat(u16::from_be_bytes([hdr[6], hdr[7]])).size();
                    let c1 = u16::from_be_bytes([hdr[12], hdr[13]]);
                    let c2 = u16::from_be_bytes([hdr[14], hdr[15]]);
                    let len = usize::from(c1)
                        .saturating_mul(usize::from(c2))
                        .saturating_mul(f1.saturating_add(f2));
                    if rest.len() < len || !take_rem(rem, len) {
                        return false;
                    }
                    let cd1 = u16::from_be_bytes([hdr[8], hdr[9]]);
                    let cd2 = u16::from_be_bytes([hdr[10], hdr[11]]);
                    if cd1 != 0 {
                        let Some(d1) = data.get(usize::from(cd1)..) else {
                            return false;
                        };
                        match class_bytes_cost(d1) {
                            Cost::Invalid => return false,
                            Cost::Unknown => {
                                if cd2 != 0 && cd2 != cd1 {
                                    let Some(d2) = data.get(usize::from(cd2)..) else {
                                        return false;
                                    };
                                    if !class_bytes_rem(d2, rem) {
                                        return false;
                                    }
                                }
                            }
                            Cost::Bytes(n) => {
                                if !take_rem(rem, n) {
                                    return false;
                                }
                                if cd2 != 0 {
                                    if cd2 == cd1 {
                                        if !take_rem(rem, n) {
                                            return false;
                                        }
                                    } else {
                                        let Some(d2) = data.get(usize::from(cd2)..) else {
                                            return false;
                                        };
                                        if !class_bytes_rem(d2, rem) {
                                            return false;
                                        }
                                    }
                                }
                            }
                        }
                    } else if cd2 != 0 {
                        let Some(d2) = data.get(usize::from(cd2)..) else {
                            return false;
                        };
                        if !class_bytes_rem(d2, rem) {
                            return false;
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
                    if be::slice_at(data, at, len).is_none() || !take_rem(rem, len) {
                        return false;
                    }
                    let ok = [10usize, 14].into_iter().all(|field| {
                        uint(data, field, 4)
                            .is_some_and(|off| target(data, off, |d| class_bytes_rem(d, rem)))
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
                    if data.len().saturating_sub(6) < len || !take_rem(rem, len) {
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
                    if !take_rem(rem, records.len()) {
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
                if fmt == 2 || TY == gpos::MARK_LIG {
                    let class_at = cw.saturating_mul(2).saturating_add(2);
                    let header = class_at
                        .saturating_add(2)
                        .saturating_add(cw.saturating_mul(2));
                    if data.len() < header {
                        return false;
                    }
                    if TY == gpos::MARK_LIG {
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
                            lig_ok = take_rem(rem, offs.len())
                                && offs.chunks_exact(w).all(|chunk| {
                                    uint(chunk, 0, w).is_some_and(|off| {
                                        target(lig_base, off, |m| {
                                            gpos::AnchorMatrix::new(m, classes, 2, w).is_ok_and(
                                                |mat| {
                                                    take_rem(
                                                        rem,
                                                        mat.rows()
                                                            .saturating_mul(usize::from(mat.cols()))
                                                            .saturating_mul(w),
                                                    )
                                                },
                                            )
                                        })
                                    })
                                });
                        } else if !take_rem(rem, 0) {
                            lig_ok = false;
                        }
                        if !lig_ok {
                            return false;
                        }
                    }
                }
            }
            gpos::CONTEXT => match children::context_body(data, fmt, rem) {
                Some(false) => return false,
                Some(true) => {}
                None => return true,
            },
            gpos::CHAIN_CONTEXT => match children::chain_body(data, fmt, rem) {
                Some(false) => return false,
                Some(true) => {}
                None => return true,
            },
            _ => return false,
        }
    } else {
        match TY {
            gsub::SINGLE => match fmt {
                1 | 3 => {
                    let (cw, dw) = if fmt == 1 { (2usize, 2usize) } else { (4, 3) };
                    if data.len() < cw.saturating_add(dw).saturating_add(2) {
                        return false;
                    }
                    return children::single_coverage_budget(data, cw, 0, rem);
                }
                2 => {
                    let Some(&[_, _, _, _, c0, c1]) = data.first_chunk::<6>() else {
                        return false;
                    };
                    let len = usize::from(u16::from_be_bytes([c0, c1])).saturating_mul(2);
                    if data.len().saturating_sub(6) < len || !take_rem(rem, len) {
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
                    if !take_rem(rem, subs.len()) {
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
                    if !take_rem(rem, off_len) {
                        return false;
                    }
                    let mut total = 0usize;
                    for &[a, b] in offsets.as_chunks::<2>().0 {
                        let off = u16::from_be_bytes([a, b]);
                        if off == 0 {
                            continue;
                        }
                        let Some(seq) = data.get(usize::from(off)..) else {
                            take_rem(rem, total);
                            return false;
                        };
                        let Some(&[sc0, sc1]) = seq.first_chunk::<2>() else {
                            take_rem(rem, total);
                            return false;
                        };
                        let len = usize::from(u16::from_be_bytes([sc0, sc1])).saturating_mul(2);
                        if seq.len().saturating_sub(2) < len {
                            take_rem(rem, total);
                            return false;
                        }
                        total = total.saturating_add(len);
                    }
                    if !take_rem(rem, total) {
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
                    if !take_rem(rem, offsets.len()) {
                        return false;
                    }
                    let ok = offsets.as_chunks::<3>().0.iter().all(|chunk| {
                        let off = be::u24(*chunk);
                        target(data, off, |seq| {
                            counted(seq, 0, 2, 3).is_ok_and(|(_, g)| take_rem(rem, g.len()))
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
                    if !take_rem(rem, off_len) {
                        return false;
                    }
                    let mut total = 0usize;
                    for &[a, b] in offsets.as_chunks::<2>().0 {
                        let off = u16::from_be_bytes([a, b]);
                        if off == 0 {
                            continue;
                        }
                        let Some(set_data) = data.get(usize::from(off)..) else {
                            take_rem(rem, total);
                            return false;
                        };
                        let Some(&[rc0, rc1]) = set_data.first_chunk::<2>() else {
                            take_rem(rem, total);
                            return false;
                        };
                        let r_len = usize::from(u16::from_be_bytes([rc0, rc1])).saturating_mul(2);
                        let Some(rule_offsets) = set_data.get(2..2usize.saturating_add(r_len))
                        else {
                            take_rem(rem, total);
                            return false;
                        };
                        total = total.saturating_add(r_len);
                        for &[ra, rb] in rule_offsets.as_chunks::<2>().0 {
                            let r_off = u16::from_be_bytes([ra, rb]);
                            if r_off == 0 {
                                continue;
                            }
                            let Some(lig) = set_data.get(usize::from(r_off)..) else {
                                take_rem(rem, total);
                                return false;
                            };
                            let Some(&[_, _, cc0, cc1]) = lig.first_chunk::<4>() else {
                                take_rem(rem, total);
                                return false;
                            };
                            let comp_bytes =
                                usize::from(u16::from_be_bytes([cc0, cc1]).saturating_sub(1))
                                    .saturating_mul(2);
                            if lig.len().saturating_sub(4) < comp_bytes {
                                take_rem(rem, total);
                                return false;
                            }
                            total = total.saturating_add(comp_bytes);
                        }
                    }
                    if !take_rem(rem, total) {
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
                    let ok = children::visit_sets(data, offsets, 3, 3, rem, |l, b| {
                        children::ligature_components_len(l, 3).is_some_and(|n| take_rem(b, n))
                    });
                    if !ok {
                        return false;
                    }
                }
                _ => return true,
            },
            gsub::CONTEXT => match children::context_body(data, fmt, rem) {
                Some(false) => return false,
                Some(true) => {}
                None => return true,
            },
            gsub::CHAIN_CONTEXT => match children::chain_body(data, fmt, rem) {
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
                let ok = children::covers(data, backtrack, gw, rem)
                    && children::covers(data, lookahead, gw, rem)
                    && take_rem(rem, subs.len());
                if !ok {
                    return false;
                }
            }
            _ => return false,
        }
    }

    if (TY == context.0 || TY == context.1) && matches!(fmt, 3 | 6) {
        return true;
    }
    let wide = match (POSITIONING, TY) {
        (false, 1) | (true, 1 | 2) => fmt >= 3,
        (_, t) if t == context.0 || t == context.1 => fmt >= 4,
        _ => fmt == 2,
    };
    let width: usize = if wide { 4 } else { 2 };
    if !wide {
        if POSITIONING && matches!(TY, 4..=6) {
            let Some(hdr) = data.first_chunk::<12>() else {
                return false;
            };
            let cov_off = u16::from_be_bytes([hdr[2], hdr[3]]);
            if cov_off != 0 {
                let Some(d) = data.get(usize::from(cov_off)..) else {
                    return false;
                };
                if !coverage_rem(d, rem) {
                    return false;
                }
            }
            let cov2_off = u16::from_be_bytes([hdr[4], hdr[5]]);
            if cov2_off != 0 {
                let Some(d) = data.get(usize::from(cov2_off)..) else {
                    return false;
                };
                if !coverage_rem(d, rem) {
                    return false;
                }
            }
            return marks_fmt1(data, TY, hdr, mark_lig_ok, rem);
        }
        let Some(&[_, _, c0, c1]) = data.first_chunk::<4>() else {
            return false;
        };
        let cov_off = u16::from_be_bytes([c0, c1]);
        if cov_off != 0 {
            let Some(d) = data.get(usize::from(cov_off)..) else {
                return false;
            };
            if !coverage_rem(d, rem) {
                return false;
            }
        }
        if (TY == context.0 || TY == context.1) && fmt == 2 {
            let count = if TY == context.0 { 1 } else { 3 };
            return (1usize..=count).all(|i| {
                be::u16_at(data, 2usize.saturating_add(i.saturating_mul(2)))
                    .is_some_and(|off| target(data, u32::from(off), |d| class_bytes_rem(d, rem)))
            });
        }
        return true;
    }
    let mut reference = |field: usize, check: fn(&[u8], &mut usize) -> bool| {
        uint(data, field, width).is_some_and(|off| target(data, off, |d| check(d, rem)))
    };
    if !reference(2, coverage_rem) {
        return false;
    }
    if (TY == context.0 || TY == context.1) && matches!(fmt, 2 | 5) {
        let count = if TY == context.0 { 1 } else { 3 };
        return (1usize..=count).all(|i| {
            reference(
                2usize.saturating_add(i.saturating_mul(width)),
                class_bytes_rem,
            )
        });
    }
    if POSITIONING && matches!(TY, 4..=6) {
        return reference(2usize.saturating_add(width), coverage_rem)
            && marks(data, TY, wide, mark_lig_ok, rem);
    }
    true
}

#[cfg(test)]
fn subtable_body(data: &[u8], ty: u16, positioning: bool, rem: &mut usize) -> bool {
    match (positioning, ty) {
        (false, 1) => subtable_body_const::<false, 1>(data, rem),
        (false, 2) => subtable_body_const::<false, 2>(data, rem),
        (false, 3) => subtable_body_const::<false, 3>(data, rem),
        (false, 4) => subtable_body_const::<false, 4>(data, rem),
        (false, 5) => subtable_body_const::<false, 5>(data, rem),
        (false, 6) => subtable_body_const::<false, 6>(data, rem),
        (false, 7) => subtable_body_const::<false, 7>(data, rem),
        (false, 8) => subtable_body_const::<false, 8>(data, rem),
        (true, 1) => subtable_body_const::<true, 1>(data, rem),
        (true, 2) => subtable_body_const::<true, 2>(data, rem),
        (true, 3) => subtable_body_const::<true, 3>(data, rem),
        (true, 4) => subtable_body_const::<true, 4>(data, rem),
        (true, 5) => subtable_body_const::<true, 5>(data, rem),
        (true, 6) => subtable_body_const::<true, 6>(data, rem),
        (true, 7) => subtable_body_const::<true, 7>(data, rem),
        (true, 8) => subtable_body_const::<true, 8>(data, rem),
        (true, 9) => subtable_body_const::<true, 9>(data, rem),
        _ => false,
    }
}

type ExtHeader<'a> = (u16, Option<(&'a [u8], u32)>);

#[inline(always)]
fn ext_header_type(data: &[u8], b: [u8; 2], extension: u16) -> Option<ExtHeader<'_>> {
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
}

#[inline(never)]
fn check_ext_chunks<const POSITIONING: bool, const CUR: u16>(
    data: &[u8],
    first_body: Option<(&[u8], u32)>,
    tail: &[[u8; 2]],
    rem: &mut usize,
) -> bool {
    let extension = if POSITIONING {
        gpos::EXTENSION
    } else {
        gsub::EXTENSION
    };
    let saved = *rem;
    let mut local_rem = saved;
    if let Some((d, inner_off)) = first_body
        && !target(d, inner_off, |t| {
            subtable_body_const::<POSITIONING, CUR>(t, &mut local_rem)
        })
    {
        *rem = if tail
            .iter()
            .any(|&rb| ext_header_type(data, rb, extension).is_none_or(|(rc, _)| rc != CUR))
        {
            saved
        } else {
            local_rem
        };
        return false;
    }
    for (i, &b) in tail.iter().enumerate() {
        let Some((cur, body)) = ext_header_type(data, b, extension) else {
            *rem = saved;
            return false;
        };
        if cur != CUR {
            *rem = saved;
            return false;
        }
        if let Some((d, inner_off)) = body
            && !target(d, inner_off, |t| {
                subtable_body_const::<POSITIONING, CUR>(t, &mut local_rem)
            })
        {
            let rest = tail.get(i.saturating_add(1)..).unwrap_or(&[]);
            *rem = if rest
                .iter()
                .any(|&rb| ext_header_type(data, rb, extension).is_none_or(|(rc, _)| rc != CUR))
            {
                saved
            } else {
                local_rem
            };
            return false;
        }
    }
    *rem = local_rem;
    true
}

#[inline(never)]
fn check_chunks<const POSITIONING: bool, const TY: u16>(
    data: &[u8],
    chunks: &[[u8; 2]],
    rem: &mut usize,
) -> bool {
    let mut local_rem = *rem;
    let ok = chunks.iter().all(|&b| {
        let off = u16::from_be_bytes(b);
        off == 0
            || data
                .get(usize::from(off)..)
                .is_some_and(|d| subtable_body_const::<POSITIONING, TY>(d, &mut local_rem))
    });
    *rem = local_rem;
    ok
}

fn lookup_bytes(data: &[u8], positioning: bool, visited: &mut usize, rem: &mut usize) -> bool {
    let Some((&[t0, t1, f0, f1, c0, c1], rest)) = data.split_first_chunk::<6>() else {
        return false;
    };
    let ty = u16::from_be_bytes([t0, t1]);
    let flag = u16::from_be_bytes([f0, f1]);
    let n = usize::from(u16::from_be_bytes([c0, c1]));
    let offsets_len = n.saturating_mul(2);
    if flag & lookup_flag::USE_MARK_FILTERING_SET != 0 && rest.len() < offsets_len.saturating_add(2)
    {
        return false;
    }
    let Some(offsets) = rest.get(..offsets_len) else {
        return false;
    };
    let extension = if positioning {
        gpos::EXTENSION
    } else {
        gsub::EXTENSION
    };
    *visited = visited.saturating_add(n);
    if !take_rem(rem, offsets_len.saturating_mul(2)) || *visited >= 0x4000 {
        return false;
    }
    let chunks = offsets.as_chunks::<2>().0;
    if ty == extension {
        let Some((&first_b, tail)) = chunks.split_first() else {
            return true;
        };
        let Some((first_cur, first_body)) = ext_header_type(data, first_b, extension) else {
            return false;
        };
        if first_cur == 0 || !known(first_cur, positioning) {
            return tail.iter().all(|&b| {
                ext_header_type(data, b, extension).is_some_and(|(rc, _)| rc == first_cur)
            });
        }
        if tail.is_empty()
            && matches!(
                (positioning, first_cur),
                (false, 1 | 4 | 6) | (true, 1 | 2 | 4 | 8)
            )
        {
            let Some((d, inner_off)) = first_body else {
                return true;
            };
            return target(d, inner_off, |t| match (positioning, first_cur) {
                (false, 1) => subtable_body_const::<false, 1>(t, rem),
                (false, 4) => subtable_body_const::<false, 4>(t, rem),
                (false, 6) => subtable_body_const::<false, 6>(t, rem),
                (true, 1) => subtable_body_const::<true, 1>(t, rem),
                (true, 2) => subtable_body_const::<true, 2>(t, rem),
                (true, 4) => subtable_body_const::<true, 4>(t, rem),
                (true, 8) => subtable_body_const::<true, 8>(t, rem),
                _ => false,
            });
        }
        return match (positioning, first_cur) {
            (false, 1) => check_ext_chunks::<false, 1>(data, first_body, tail, rem),
            (false, 2) => check_ext_chunks::<false, 2>(data, first_body, tail, rem),
            (false, 3) => check_ext_chunks::<false, 3>(data, first_body, tail, rem),
            (false, 4) => check_ext_chunks::<false, 4>(data, first_body, tail, rem),
            (false, 5) => check_ext_chunks::<false, 5>(data, first_body, tail, rem),
            (false, 6) => check_ext_chunks::<false, 6>(data, first_body, tail, rem),
            (false, 8) => check_ext_chunks::<false, 8>(data, first_body, tail, rem),
            (true, 1) => check_ext_chunks::<true, 1>(data, first_body, tail, rem),
            (true, 2) => check_ext_chunks::<true, 2>(data, first_body, tail, rem),
            (true, 3) => check_ext_chunks::<true, 3>(data, first_body, tail, rem),
            (true, 4) => check_ext_chunks::<true, 4>(data, first_body, tail, rem),
            (true, 5) => check_ext_chunks::<true, 5>(data, first_body, tail, rem),
            (true, 6) => check_ext_chunks::<true, 6>(data, first_body, tail, rem),
            (true, 7) => check_ext_chunks::<true, 7>(data, first_body, tail, rem),
            (true, 8) => check_ext_chunks::<true, 8>(data, first_body, tail, rem),
            _ => false,
        };
    }
    if let &[b] = chunks
        && matches!(
            (positioning, ty),
            (false, 1 | 4 | 6) | (true, 1 | 2 | 4 | 8)
        )
    {
        let off = u16::from_be_bytes(b);
        if off == 0 {
            return true;
        }
        let Some(d) = data.get(usize::from(off)..) else {
            return false;
        };
        return match (positioning, ty) {
            (false, 1) => subtable_body_const::<false, 1>(d, rem),
            (false, 4) => subtable_body_const::<false, 4>(d, rem),
            (false, 6) => subtable_body_const::<false, 6>(d, rem),
            (true, 1) => subtable_body_const::<true, 1>(d, rem),
            (true, 2) => subtable_body_const::<true, 2>(d, rem),
            (true, 4) => subtable_body_const::<true, 4>(d, rem),
            (true, 8) => subtable_body_const::<true, 8>(d, rem),
            _ => true,
        };
    }
    match (positioning, ty) {
        (false, 1) => check_chunks::<false, 1>(data, chunks, rem),
        (false, 2) => check_chunks::<false, 2>(data, chunks, rem),
        (false, 3) => check_chunks::<false, 3>(data, chunks, rem),
        (false, 4) => check_chunks::<false, 4>(data, chunks, rem),
        (false, 5) => check_chunks::<false, 5>(data, chunks, rem),
        (false, 6) => check_chunks::<false, 6>(data, chunks, rem),
        (false, 7) => check_chunks::<false, 7>(data, chunks, rem),
        (false, 8) => check_chunks::<false, 8>(data, chunks, rem),
        (true, 1) => check_chunks::<true, 1>(data, chunks, rem),
        (true, 2) => check_chunks::<true, 2>(data, chunks, rem),
        (true, 3) => check_chunks::<true, 3>(data, chunks, rem),
        (true, 4) => check_chunks::<true, 4>(data, chunks, rem),
        (true, 5) => check_chunks::<true, 5>(data, chunks, rem),
        (true, 6) => check_chunks::<true, 6>(data, chunks, rem),
        (true, 7) => check_chunks::<true, 7>(data, chunks, rem),
        (true, 8) => check_chunks::<true, 8>(data, chunks, rem),
        (true, 9) => check_chunks::<true, 9>(data, chunks, rem),
        _ => true,
    }
}

fn lookup(value: Lookup<'_>, positioning: bool, visited: &mut usize, rem: &mut usize) -> bool {
    lookup_bytes(value.data(), positioning, visited, rem)
}

pub(super) fn inspect(
    list: LookupList<'_>,
    positioning: bool,
    budget: &mut Budget,
    visited: &mut usize,
) -> bool {
    let mut rem = budget.0;
    let ok = 'check: {
        if !take_rem(&mut rem, list.offsets.len()) {
            break 'check false;
        }
        if !list.is_wide() {
            break 'check list.offsets.as_chunks::<2>().0.iter().all(|&[a, b]| {
                let off = u16::from_be_bytes([a, b]);
                off == 0
                    || list
                        .data()
                        .get(usize::from(off)..)
                        .is_some_and(|d| lookup_bytes(d, positioning, visited, &mut rem))
            });
        }
        (0..list.len()).all(|i| match list.lookup(i) {
            Ok(Some(value)) => lookup(value, positioning, visited, &mut rem),
            Ok(None) => true,
            Err(_) => false,
        })
    };
    budget.0 = rem;
    ok
}

fn marks_fmt1(
    data: &[u8],
    ty: u16,
    hdr: &[u8; 12],
    mark_lig_ok: bool,
    budget_rem: &mut usize,
) -> bool {
    let count = u16::from_be_bytes([hdr[6], hdr[7]]);
    let marks_off = u16::from_be_bytes([hdr[8], hdr[9]]);
    let second_off = u16::from_be_bytes([hdr[10], hdr[11]]);
    let mut rem = *budget_rem;
    let ok = 'check: {
        if marks_off != 0 {
            let Some(m) = data.get(usize::from(marks_off)..) else {
                break 'check false;
            };
            let Some((&[mc0, mc1], m_rest)) = m.split_first_chunk::<2>() else {
                break 'check false;
            };
            let rows_len = usize::from(u16::from_be_bytes([mc0, mc1])).saturating_mul(4);
            let Some(rows) = m_rest.get(..rows_len) else {
                break 'check false;
            };
            if !take_rem(&mut rem, rows.len()) {
                break 'check false;
            }
            for &[_, _, a0, a1] in rows.as_chunks::<4>().0 {
                let off = u16::from_be_bytes([a0, a1]);
                if off != 0 {
                    let Some(d) = m.get(usize::from(off)..) else {
                        break 'check false;
                    };
                    if let Some(ah) = d.first_chunk::<10>() {
                        if u16::from_be_bytes([ah[0], ah[1]]) == 3
                            && u32::from_be_bytes([ah[6], ah[7], ah[8], ah[9]]) != 0
                        {
                            let (dev_ok, new_rem) = anchor_fmt3_devices(d, ah, rem);
                            rem = new_rem;
                            if !dev_ok {
                                break 'check false;
                            }
                        }
                    } else if let Some(&[f0, f1, ..]) = d.first_chunk::<6>() {
                        match u16::from_be_bytes([f0, f1]) {
                            1 => {}
                            2 if d.len() < 8 => break 'check false,
                            3 => break 'check false,
                            _ => {}
                        }
                    } else {
                        let Some(&[f0, f1]) = d.first_chunk::<2>() else {
                            break 'check false;
                        };
                        if matches!(u16::from_be_bytes([f0, f1]), 1..=3) {
                            break 'check false;
                        }
                    }
                }
            }
        }
        if ty == gpos::MARK_LIG {
            break 'check second_off == 0 || mark_lig_ok;
        }
        if second_off != 0 {
            let Some(t) = data.get(usize::from(second_off)..) else {
                break 'check false;
            };
            let Some((&[rc0, rc1], t_rest)) = t.split_first_chunk::<2>() else {
                break 'check false;
            };
            let len = usize::from(u16::from_be_bytes([rc0, rc1]))
                .saturating_mul(usize::from(count).saturating_mul(2));
            if t_rest.len() < len || !take_rem(&mut rem, len) {
                break 'check false;
            }
        }
        true
    };
    *budget_rem = rem;
    ok
}

fn marks(data: &[u8], ty: u16, wide: bool, mark_lig_ok: bool, rem: &mut usize) -> bool {
    if !wide {
        let Some(hdr) = data.first_chunk::<12>() else {
            return false;
        };
        return marks_fmt1(data, ty, hdr, mark_lig_ok, rem);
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
            take_rem(rem, rows.len())
                && rows
                    .chunks_exact(stride)
                    .all(|r| uint(r, 2, w).is_some_and(|off| target(m, off, |d| anchor(d, rem))))
        })
    }) && uint(data, second_at, cw).is_some_and(|off| {
        if ty == gpos::MARK_LIG {
            off == 0 || mark_lig_ok
        } else {
            target(data, off, |t| {
                gpos::AnchorMatrix::new(t, count, if ty == gpos::MARK_BASE { w } else { 2 }, w)
                    .is_ok_and(|m| {
                        take_rem(
                            rem,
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
fn anchor_fmt3_hinting_devices(data: &[u8], hdr: &[u8; 10], mut rem: usize) -> (bool, usize) {
    let x_off = u16::from_be_bytes([hdr[6], hdr[7]]);
    let y_off = u16::from_be_bytes([hdr[8], hdr[9]]);
    let mut x_cost = 0usize;
    if x_off != 0 {
        let Some(d) = data.get(usize::from(x_off)..) else {
            return (false, rem);
        };
        let Some(&[s0, s1, e0, e1, f0, f1]) = d.first_chunk::<6>() else {
            return (false, rem);
        };
        let fmt = u16::from_be_bytes([f0, f1]);
        if (1..=3).contains(&fmt) {
            let needed = crate::device::size(
                u16::from_be_bytes([s0, s1]),
                u16::from_be_bytes([e0, e1]),
                fmt,
            );
            if d.len() < needed || !take_rem(&mut rem, needed) {
                return (false, rem);
            }
            x_cost = needed;
        }
    }
    if y_off != 0 {
        if y_off == x_off {
            if x_cost != 0 && !take_rem(&mut rem, x_cost) {
                return (false, rem);
            }
        } else {
            let Some(d) = data.get(usize::from(y_off)..) else {
                return (false, rem);
            };
            let Some(&[s0, s1, e0, e1, f0, f1]) = d.first_chunk::<6>() else {
                return (false, rem);
            };
            let fmt = u16::from_be_bytes([f0, f1]);
            if (1..=3).contains(&fmt) {
                let needed = crate::device::size(
                    u16::from_be_bytes([s0, s1]),
                    u16::from_be_bytes([e0, e1]),
                    fmt,
                );
                if d.len() < needed || !take_rem(&mut rem, needed) {
                    return (false, rem);
                }
            }
        }
    }
    (true, rem)
}

#[inline(always)]
fn anchor_fmt3_devices(data: &[u8], hdr: &[u8; 10], rem: usize) -> (bool, usize) {
    let x_off = u16::from_be_bytes([hdr[6], hdr[7]]);
    let y_off = u16::from_be_bytes([hdr[8], hdr[9]]);
    if x_off != 0 {
        let Some(dev) = data
            .get(usize::from(x_off)..)
            .and_then(|d| d.first_chunk::<6>())
        else {
            return (false, rem);
        };
        let fmt = u16::from_be_bytes([dev[4], dev[5]]);
        if (1..=3).contains(&fmt) {
            return anchor_fmt3_hinting_devices(data, hdr, rem);
        }
    }
    if y_off != 0 && y_off != x_off {
        let Some(dev) = data
            .get(usize::from(y_off)..)
            .and_then(|d| d.first_chunk::<6>())
        else {
            return (false, rem);
        };
        let fmt = u16::from_be_bytes([dev[4], dev[5]]);
        if (1..=3).contains(&fmt) {
            return anchor_fmt3_hinting_devices(data, hdr, rem);
        }
    }
    (true, rem)
}

fn anchor_fmt3(data: &[u8], rem: &mut usize) -> bool {
    let Some(hdr) = data.first_chunk::<10>() else {
        return false;
    };
    if u32::from_be_bytes([hdr[6], hdr[7], hdr[8], hdr[9]]) == 0 {
        return true;
    }
    let (ok, new_rem) = anchor_fmt3_devices(data, hdr, *rem);
    *rem = new_rem;
    ok
}

#[inline(always)]
fn anchor(data: &[u8], rem: &mut usize) -> bool {
    let Some(&[f0, f1]) = data.first_chunk::<2>() else {
        return false;
    };
    match u16::from_be_bytes([f0, f1]) {
        1 => data.len() >= 6,
        2 => data.len() >= 8,
        3 => anchor_fmt3(data, rem),
        _ => true,
    }
}

#[cfg(test)]
mod adr0474_tests {
    use super::*;

    fn build_mark_base_rows(
        buf: &mut [u8; 96],
        anchors: &[&[u8]],
        matrix_rows: Option<u16>,
    ) -> usize {
        buf.fill(0);
        // classCount = 1
        if let Some(s) = buf.get_mut(6..8) {
            s.copy_from_slice(&1u16.to_be_bytes());
        }
        let mut cursor = 12usize;
        if let Some(rows) = matrix_rows {
            // Place BaseArray before MarkArray so the final anchor sits at end-of-table.
            let second_off = u16::try_from(cursor).unwrap_or(0);
            if let Some(s) = buf.get_mut(10..12) {
                s.copy_from_slice(&second_off.to_be_bytes());
            }
            if let Some(s) = buf.get_mut(cursor..cursor.saturating_add(2)) {
                s.copy_from_slice(&rows.to_be_bytes());
            }
            cursor = cursor
                .saturating_add(2)
                .saturating_add(usize::from(rows).saturating_mul(2));
        }
        let marks_off = u16::try_from(cursor).unwrap_or(0);
        if let Some(s) = buf.get_mut(8..10) {
            s.copy_from_slice(&marks_off.to_be_bytes());
        }
        let rows_start = cursor;
        let mark_arr_len = 2usize.saturating_add(anchors.len().saturating_mul(4));
        if let Some(s) = buf.get_mut(rows_start..rows_start.saturating_add(2)) {
            s.copy_from_slice(&u16::try_from(anchors.len()).unwrap_or(0).to_be_bytes());
        }
        cursor = rows_start.saturating_add(mark_arr_len);
        for (i, anc) in anchors.iter().enumerate() {
            let anc_rel = u16::try_from(cursor.saturating_sub(rows_start)).unwrap_or(0);
            let next_cursor = cursor.saturating_add(anc.len());
            if let Some(dst) = buf.get_mut(cursor..next_cursor) {
                dst.copy_from_slice(anc);
            }
            cursor = next_cursor;
            let row_at = rows_start
                .saturating_add(2)
                .saturating_add(i.saturating_mul(4));
            if let Some(s) = buf.get_mut(row_at.saturating_add(2)..row_at.saturating_add(4)) {
                s.copy_from_slice(&anc_rel.to_be_bytes());
            }
        }
        cursor
    }

    #[test]
    fn adr0474_i1_marks_fmt1_local_rem_writes_back_on_ok_and_err() {
        // Format 3 anchor with zero device offsets [0; 4]
        let anc3_zero = [0, 3, 0, 10, 0, 20, 0, 0, 0, 0];
        // Format 3 anchor with Device format 1 (8 bytes total: 6 hdr + 2 delta word)
        let anc3_dev1 = [
            0, 3, 0, 10, 0, 20, 0, 10, 0, 0, // anchor + x_dev_off=10, y_dev_off=0
            0, 10, 0, 11, 0, 1, 0x12, 0x00, // Device fmt 1 (len = 8)
        ];
        // Format 3 anchor with non-1..=3 Device format 0x8000 (VariationIndex, ignored by budget)
        let anc3_var = [
            0, 3, 0, 10, 0, 20, 0, 10, 0, 0, // anchor + x_dev_off=10
            0, 0, 0, 1, 0x80, 0x00, // VariationIndex (len = 6, not 1..=3)
        ];

        let mut buf = [0u8; 96];
        let total = build_mark_base_rows(&mut buf, &[&anc3_zero, &anc3_dev1, &anc3_var], Some(2));
        let table = buf.get(..total).unwrap_or(&[]);
        let Some(hdr) = table.first_chunk::<12>() else {
            return;
        };
        // Cost: rows.len() = 12, anc3_dev1 device = 8, matrix = 2 * 1 * 2 = 4 -> total 24
        let mut b_ok = Budget(30);
        assert!(marks_fmt1(table, gpos::MARK_BASE, hdr, true, &mut b_ok.0));
        assert_eq!(b_ok.0, 6);

        // Exhaust inside anchor_fmt3_devices on row 1 (start with 20 -> 20 - 12 - 8 = 0)
        let mut b_dev_exhaust = Budget(20);
        assert!(!marks_fmt1(
            table,
            gpos::MARK_BASE,
            hdr,
            true,
            &mut b_dev_exhaust.0
        ));
        assert_eq!(b_dev_exhaust.0, 0);

        // Exhaust inside second_off matrix (start with 24 -> 24 - 12 - 8 - 4 = 0)
        let mut b_mat_exhaust = Budget(24);
        assert!(!marks_fmt1(
            table,
            gpos::MARK_BASE,
            hdr,
            true,
            &mut b_mat_exhaust.0
        ));
        assert_eq!(b_mat_exhaust.0, 0);

        // Truncated anchor fmt3 (< 10B) on row 1 after row 0 deducted rows.len() and dev1 deducted 8:
        let anc3_short = [0, 3, 0, 10, 0, 20, 0, 0, 0]; // 9 bytes
        let mut bad_buf = [0u8; 96];
        let bad_total = build_mark_base_rows(&mut bad_buf, &[&anc3_dev1, &anc3_short], None);
        let bad_table = bad_buf.get(..bad_total).unwrap_or(&[]);
        let Some(bad_hdr) = bad_table.first_chunk::<12>() else {
            return;
        };
        let mut b_err = Budget(30);
        // rows.len() = 8, anc3_dev1 = 8 -> 30 - 16 = 14 written back on Err
        assert!(!marks_fmt1(
            bad_table,
            gpos::MARK_BASE,
            bad_hdr,
            true,
            &mut b_err.0
        ));
        assert_eq!(b_err.0, 14);
    }
}

#[cfg(test)]
mod adr0477_tests {
    use super::*;

    #[test]
    fn adr0477_i1_take_rem_and_extension_mismatch_budget_restore() {
        let mut r = 10usize;
        assert!(take_rem(&mut r, 4));
        assert_eq!(r, 6);
        assert!(!take_rem(&mut r, 6));
        assert_eq!(r, 0);
        assert!(!take_rem(&mut r, 1));
        assert_eq!(r, 0);

        // Build a narrow LookupList with 1 GSUB Extension lookup (type 7) containing 2 subtables:
        // subtable 0: valid fmt=1 Extension wrapping valid SingleSubst fmt=1 (cost: 4 bytes coverage)
        // subtable 1: mismatched inner type 2 (MultipleSubst) after spending 4 bytes on subtable 0.
        // Lookup header: ty=7(2), flag=0(2), count=2(2), off0=10(2), off1=30(2) -> 10B;
        // LookupList: count=1(2), off=4(2) -> 4B.
        #[rustfmt::skip]
        let list_bytes: [u8; 46] = [
            // LookupList (at 0): count=1, off[0]=4
            0, 1, 0, 4,
            // Lookup (at 4): ty=7, flag=0, subCount=2, subOff[0]=10, subOff[1]=30
            0, 7, 0, 0, 0, 2, 0, 10, 0, 30,
            // Ext subtable 0 (at 14): fmt=1, innerType=1, innerOff=8
            0, 1, 0, 1, 0, 0, 0, 8,
            // SingleSubst fmt=1 (at 22, 12 bytes): fmt=1, covOff=6, delta=1; Coverage fmt=1 count=1 [1] (cost=2)
            0, 1, 0, 6, 0, 1, 0, 1, 0, 1, 0, 1,
            // Ext subtable 1 (at 34, 12 bytes): fmt=1, innerType=2, innerOff=8
            0, 1, 0, 2, 0, 0, 0, 8,
            // Dummy body (at 42, 4 bytes)
            0, 1, 0, 4,
        ];
        let list = LookupList::new(&list_bytes, false);
        assert!(list.is_ok());
        if let Ok(list) = list {
            // inspect takes list.offsets.len() = 2, lookup_bytes takes offsets_len*2 = 8 -> saved = 100 - 10 = 90.
            // subtable 0 spends SingleSubst coverage 2 + 2 = 4 if no mismatch, then subtable 1 mismatches -> restores 90!
            let mut budget = Budget(100);
            let mut visited = 0usize;
            assert!(!inspect(list, false, &mut budget, &mut visited));
            assert_eq!(budget.0, 90);
        }

        // If subtable 0 fails inside SingleSubst AND subtable 1 still mismatches innerType=2,
        // inspect still restores saved (90).
        let mut bad_sub0 = list_bytes;
        // Truncate innerOff of ext subtable 0 past end of slice so subtable 0 fails:
        if let Some(b) = bad_sub0.get_mut(21) {
            *b = 99;
        }
        let bad_list = LookupList::new(&bad_sub0, false);
        assert!(bad_list.is_ok());
        if let Ok(bad_list) = bad_list {
            let mut b2 = Budget(100);
            let mut v2 = 0usize;
            assert!(!inspect(bad_list, false, &mut b2, &mut v2));
            assert_eq!(b2.0, 90);
        }

        // If subtable 1 matches innerType=1 (instead of mismatching) when subtable 1 fails OOB,
        // spent rem from subtable 0 is NOT rolled back.
        let mut same_type = list_bytes;
        if let Some(b) = same_type.get_mut(37) {
            *b = 1;
        }
        if let Some(b) = same_type.get_mut(41) {
            *b = 99;
        }
        let list_same = LookupList::new(&same_type, false);
        assert!(list_same.is_ok());
        if let Ok(list_same) = list_same {
            let mut b3 = Budget(100);
            let mut v3 = 0usize;
            assert!(!inspect(list_same, false, &mut b3, &mut v3));
            assert!(b3.0 < 90);
        }
    }

    #[test]
    fn adr0477_i2_subtable_rem_writeback_on_ok_and_exhaust() {
        // GPOS Single fmt=2 (uses single_coverage_budget + covers):
        // fmt=2(2), covOff=8(2), valFmt=0(2), glyphCount=2(2), Coverage fmt=1 count=2 [1, 2] (8B)
        #[rustfmt::skip]
        let single_gpos: [u8; 16] = [
            0, 2, 0, 8, 0, 0, 0, 2,
            0, 1, 0, 2, 0, 1, 0, 2,
        ];
        // single_coverage_budget cost: covOff(2) -> target -> Coverage(1): count=2 -> 2*2=4 bytes
        let mut rem_ok = 20usize;
        assert!(subtable_body(&single_gpos, gpos::SINGLE, true, &mut rem_ok));
        assert_eq!(rem_ok, 16);

        let mut rem_exact_exhaust = 4usize;
        assert!(!subtable_body(
            &single_gpos,
            gpos::SINGLE,
            true,
            &mut rem_exact_exhaust
        ));
        assert_eq!(rem_exact_exhaust, 0);

        // GSUB Context fmt=1 (uses visit_sets + context_body + covers):
        // fmt=1(2), covOff=12(2), ruleSetCount=1(2), ruleSetOff[0]=18(2), spare=0(4)? Wait:
        // header is 6 + 2 = 8 bytes: fmt=1(2), covOff=8(2), count=1(2), ruleSetOff[0]=14(2)
        // Coverage (at 8, 6B): fmt=1, count=1, [1]
        // RuleSet (at 14, 4B): ruleCount=1, ruleOff[0]=4
        // Rule (at 18, 6B): glyphCount=2, substCount=1, input[0]=2, subst=(0, 0)
        #[rustfmt::skip]
        let ctx_sub: [u8; 24] = [
            0, 1, 0, 8, 0, 1, 0, 14,
            0, 1, 0, 1, 0, 1,
            0, 1, 0, 4,
            0, 2, 0, 1, 0, 2,
        ];
        // Invalid rule missing subst record (rule needs 4 + 2*(2-1) + 4*1 = 10B, only 6B present ->
        // visit_sets deducts rule_set_offsets(2) + rule_offsets(2) = 4 before context_body fails -> 20 - 4 = 16).
        let mut rem_ctx_err = 20usize;
        assert!(!subtable_body(
            &ctx_sub,
            gsub::CONTEXT,
            false,
            &mut rem_ctx_err
        ));
        assert_eq!(rem_ctx_err, 16);

        // Complete valid GSUB Context fmt=1 spends rule_set(2) + rule(2) + rule_bytes(6) + cov(2) = 12.
        #[rustfmt::skip]
        let ctx_ok: [u8; 28] = [
            0, 1, 0, 8, 0, 1, 0, 14,
            0, 1, 0, 1, 0, 1,
            0, 1, 0, 4,
            0, 2, 0, 1, 0, 2, 0, 0, 0, 0,
        ];
        let mut rem_ctx_ok = 20usize;
        assert!(subtable_body(
            &ctx_ok,
            gsub::CONTEXT,
            false,
            &mut rem_ctx_ok
        ));
        assert_eq!(rem_ctx_ok, 8);
    }
}

#[cfg(test)]
mod adr0481_tests {
    use super::*;

    fn ext_single_fail_bytes() -> [u8; 56] {
        // Lookup (at 0): ty=7 (GSUB Extension), flag=0, subCount=3,
        // off[0]=12, off[1]=32, off[2]=44
        // Note: Lookup bytes cost in lookup_bytes is offsets_len*2 = 12 -> saved = 1_000_000 - 12 = 999_988.
        #[rustfmt::skip]
        let b: [u8; 56] = [
            // Header (12B): ty=7, flag=0, count=3, offs=[12, 32, 44]
            0, 7, 0, 0, 0, 3, 0, 12, 0, 32, 0, 44,
            // Ext 0 (at 12, 8B): fmt=1, innerType=1 (Single), innerOff=8
            0, 1, 0, 1, 0, 0, 0, 8,
            // SingleSubst fmt=2 (at 20, 12B): fmt=2, covOff=6, glyphCount=2 -> coverage fails OOB
            // coverage_rem + reference spends 2 (covOff) before failing coverage OOB? Let's make
            // SingleSubst fmt=2 valid-ish Context or MultipleSubst, or wait:
            // MultipleSubst (inner=2) with covOff=8 (valid cov=[1,2]) + seqCount=1, seqOff[0]=99 -> OOB!
            // Here we use SingleSubst fmt=1 with valid Coverage at 6..12 and 2-glyph range?
            // Simpler: SingleSubst fmt=2 covOff=6, count=2, subst[0]=10, subst[1]=11? No, 12B fits Coverage fmt=1(1 glyph)=6B:
            // Let's use Context fmt=1? Even simpler: valid Ext 0 header, MultiSubst fmt=1 in 12B:
            // fmt=1(2), covOff=6(2), count=1(2) -> cov at 6..12 (6B) -> spends cov(2) + seqOff(2)=4; wait covOff=6 needs offset past end:
            // Put valid Coverage fmt=1 count=1 [5] (6B) at offset 6..12, seqOff[0]=99 (at 4..6? No, header is 6+2=8B).
            // So put SingleSubst fmt=1 (covOff=6, delta=1) at 20..32 AND make Ext 0 valid! Wait: to fail Ext 0 AFTER spending rem:
            // put innerType=6 (ChainContext) or 2 (MultiSubst) or check Ext 1 failing after Ext 0 succeeds!
            0, 1, 0, 6, 0, 1, 0, 1, 0, 1, 0, 5,
            // Ext 1 (at 32, 12B): fmt=1, innerType=1, innerOff=8 -> 4B truncated SingleSubst (fails!)
            0, 1, 0, 1, 0, 0, 0, 8,
            0, 1, 0, 99,
            // Ext 2 (at 44, 12B): fmt=1, innerType=1, innerOff=8 -> valid 4B? Wait, innerOff=8 needs >=6B; pad?
            // Wait: if innerType=2 (mismatch), check_ext_chunks skips inner body of Ext 2!
            0, 1, 0, 1, 0, 0, 0, 8,
            0, 1, 0, 6,
        ];
        b
    }

    #[test]
    fn adr0481_i1_extension_large_budget_rem_restore_and_sentinel() {
        // 1. Large budget (`1_000_000`): Ext 0 succeeds (spends Coverage 2B + ... -> rem < saved),
        // Ext 1 fails inside subtable body, and `rest` (Ext 2):
        //   - When Ext 2 mismatches type (innerType = 2), `*rem` MUST restore to `saved = 999_988`.
        //   - When Ext 2 is null (off = 0) or non-fmt1 (fmt = 2), `*rem` MUST restore to `saved`.
        //   - When Ext 2 matches innerType = 1, `*rem` MUST keep `local_rem < saved` (not restored).
        let mut mismatch_tail = ext_single_fail_bytes();
        // Make Ext 2 innerType = 2 (mismatch with CUR = 1). Ext 2 starts at offset 44: bytes 46..48.
        if let Some(b) = mismatch_tail.get_mut(47) {
            *b = 2;
        }
        let mut rem = 1_000_000usize;
        let mut visited = 0usize;
        assert!(!lookup_bytes(&mismatch_tail, false, &mut visited, &mut rem));
        assert_eq!(rem, 1_000_000 - 12);

        // Ext 2 null offset (off[2] = 0 -> bytes 10..12) also differs from CUR=1 -> restores saved.
        let mut null_tail = ext_single_fail_bytes();
        if let Some(s) = null_tail.get_mut(10..12) {
            s.copy_from_slice(&[0, 0]);
        }
        let mut rem_null = 1_000_000usize;
        let mut vis_null = 0usize;
        assert!(!lookup_bytes(
            &null_tail,
            false,
            &mut vis_null,
            &mut rem_null
        ));
        assert_eq!(rem_null, 1_000_000 - 12);

        // Ext 2 non-fmt1 (fmt = 2 -> sentinel 0 != CUR=1) -> restores saved.
        let mut non_fmt1_tail = ext_single_fail_bytes();
        if let Some(b) = non_fmt1_tail.get_mut(45) {
            *b = 2;
        }
        let mut rem_nf = 1_000_000usize;
        let mut vis_nf = 0usize;
        assert!(!lookup_bytes(
            &non_fmt1_tail,
            false,
            &mut vis_nf,
            &mut rem_nf
        ));
        assert_eq!(rem_nf, 1_000_000 - 12);

        // Ext 2 nested extension (innerType = 7 -> ext_header_type returns None) -> restores saved.
        let mut ext_in_tail = ext_single_fail_bytes();
        if let Some(s) = ext_in_tail.get_mut(46..48) {
            s.copy_from_slice(&gsub::EXTENSION.to_be_bytes());
        }
        let mut rem_ext = 1_000_000usize;
        let mut vis_ext = 0usize;
        assert!(!lookup_bytes(
            &ext_in_tail,
            false,
            &mut vis_ext,
            &mut rem_ext
        ));
        assert_eq!(rem_ext, 1_000_000 - 12);

        // When Ext 2 matches innerType = 1, spent budget from Ext 0 + Ext 1 is preserved (`< saved`).
        let mut matching_tail = ext_single_fail_bytes();
        let mut rem_match = 1_000_000usize;
        let mut vis_match = 0usize;
        assert!(!lookup_bytes(
            &matching_tail,
            false,
            &mut vis_match,
            &mut rem_match
        ));
        assert!(rem_match < 1_000_000 - 12);
        // Also corrupt Ext 0 inner body when first_body fails directly:
        if let Some(b) = matching_tail.get_mut(23) {
            *b = 99;
        }
        let mut rem_first_fail = 1_000_000usize;
        let mut vis_ff = 0usize;
        assert!(!lookup_bytes(
            &matching_tail,
            false,
            &mut vis_ff,
            &mut rem_first_fail
        ));
        assert!(rem_first_fail < 1_000_000 - 12);
        // Same first_body failure with mismatched Ext 2 -> restores saved!
        if let Some(b) = matching_tail.get_mut(47) {
            *b = 2;
        }
        let mut rem_first_mismatch = 1_000_000usize;
        let mut vis_fm = 0usize;
        assert!(!lookup_bytes(
            &matching_tail,
            false,
            &mut vis_fm,
            &mut rem_first_mismatch
        ));
        assert_eq!(rem_first_mismatch, 1_000_000 - 12);

        // 2. Leading Option<u16> sentinel (0 for null or non-fmt1, plus unknown innerType):
        // Subtable 0 = null (off=0 -> 0), Subtable 1 = non-fmt1 (fmt=2 -> 0) -> shares sentinel 0 -> Accepted, rem == saved.
        #[rustfmt::skip]
        let null_and_non_fmt1: [u8; 18] = [
            0, 7, 0, 0, 0, 2, 0, 0, 0, 10,
            0, 2, 0, 99, 0, 0, 0, 0,
        ];
        let mut rem_sent = 1_000_000usize;
        let mut vis_sent = 0usize;
        assert!(lookup_bytes(
            &null_and_non_fmt1,
            false,
            &mut vis_sent,
            &mut rem_sent
        ));
        assert_eq!(rem_sent, 1_000_000 - 8);

        // Subtable 0 = null (0), Subtable 1 = fmt=1 innerType=1 -> sentinel mismatch -> Rejected, rem == saved.
        let mut null_then_fmt1 = null_and_non_fmt1;
        if let Some(s) = null_then_fmt1.get_mut(11..14) {
            s.copy_from_slice(&[1, 0, 1]);
        }
        let mut rem_nf1 = 1_000_000usize;
        let mut vis_nf1 = 0usize;
        assert!(!lookup_bytes(
            &null_then_fmt1,
            false,
            &mut vis_nf1,
            &mut rem_nf1
        ));
        assert_eq!(rem_nf1, 1_000_000 - 8);

        // Subtable 0 = fmt=1 unknown innerType=99, Subtable 1 = fmt=1 unknown innerType=99 -> Accepted;
        // if Subtable 1 = innerType=98 -> Rejected.
        #[rustfmt::skip]
        let mut unknown_pair: [u8; 26] = [
            0, 7, 0, 0, 0, 2, 0, 10, 0, 18,
            0, 1, 0, 99, 0, 0, 0, 8,
            0, 1, 0, 99, 0, 0, 0, 8,
        ];
        let mut rem_unk = 1_000_000usize;
        let mut vis_unk = 0usize;
        assert!(lookup_bytes(
            &unknown_pair,
            false,
            &mut vis_unk,
            &mut rem_unk
        ));
        assert_eq!(rem_unk, 1_000_000 - 8);
        if let Some(b) = unknown_pair.get_mut(21) {
            *b = 98;
        }
        let mut rem_unk_bad = 1_000_000usize;
        let mut vis_unk_bad = 0usize;
        assert!(!lookup_bytes(
            &unknown_pair,
            false,
            &mut vis_unk_bad,
            &mut rem_unk_bad
        ));
        assert_eq!(rem_unk_bad, 1_000_000 - 8);
    }
}

#[cfg(test)]
mod adr0492_tests {
    use super::*;

    #[test]
    fn adr0492_i2_anchor_fmt3_devices_budget_dedup_variation_and_short_device() {
        // Anchor fmt 3 (10B header): fmt=3, x=0, y=0, x_off=10, y_off=10.
        // Shared Device fmt=1 at offset 10: start=10, end=12, fmt=1 -> size = ((2>>3)+1)*2+6 = 8B.
        #[rustfmt::skip]
        let shared_dev: [u8; 18] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 10,
            0, 10, 0, 12, 0, 1, 0x12, 0x34,
        ];
        let hdr: &[u8; 10] = shared_dev.first_chunk::<10>().unwrap_or(&[0; 10]);

        // Duplicate x_off == y_off must deduct 8 twice (16 total).
        let (ok, rem) = anchor_fmt3_devices(&shared_dev, hdr, 17);
        assert!(ok);
        assert_eq!(rem, 1);

        // Exact boundary 16 fails on the second deduction (`take_rem` requires *rem > n).
        let (ok, rem) = anchor_fmt3_devices(&shared_dev, hdr, 16);
        assert!(!ok);
        assert_eq!(rem, 0);

        // VariationIndex (0x8000): 6-byte header valid, cost 0.
        #[rustfmt::skip]
        let var_idx: [u8; 16] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 10,
            0, 0, 0, 1, 0x80, 0x00,
        ];
        let vhdr: &[u8; 10] = var_idx.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&var_idx, vhdr, 5);
        assert!(ok);
        assert_eq!(rem, 5);

        // Malformed short VariationIndex (< 6 bytes) must fail.
        let (ok, rem) = anchor_fmt3_devices(&var_idx[..15], vhdr, 100);
        assert!(!ok);
        assert_eq!(rem, 100);

        // x_off valid (cost 8), y_off malformed short (< 6 bytes) -> fails after x_off deduction.
        #[rustfmt::skip]
        let x_ok_y_short: [u8; 22] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 18,
            0, 10, 0, 12, 0, 1, 0x12, 0x34,
            0, 10, 0, 12,
        ];
        let xhdr: &[u8; 10] = x_ok_y_short.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&x_ok_y_short, xhdr, 100);
        assert!(!ok);
        assert_eq!(rem, 92);

        // x_off valid (cost 8), y_off valid Device (cost 10) -> budget 18 fails on y_off (`rem = 0`).
        #[rustfmt::skip]
        let x_ok_y_exhaust: [u8; 28] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 18,
            0, 10, 0, 12, 0, 1, 0x12, 0x34,
            0, 10, 0, 20, 0, 1, 0, 0, 0, 0,
        ];
        let ehdr: &[u8; 10] = x_ok_y_exhaust.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&x_ok_y_exhaust, ehdr, 18);
        assert!(!ok);
        assert_eq!(rem, 0);

        // Device fmt=1..=3 with startSize > endSize: cost is 6B header only.
        #[rustfmt::skip]
        let start_gt_end: [u8; 16] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 0,
            0, 20, 0, 10, 0, 2,
        ];
        let sge_hdr: &[u8; 10] = start_gt_end.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&start_gt_end, sge_hdr, 7);
        assert!(ok);
        assert_eq!(rem, 1);
        let (ok, rem) = anchor_fmt3_devices(&start_gt_end, sge_hdr, 6);
        assert!(!ok);
        assert_eq!(rem, 0);

        // Reserved deltaFormat (0 and 4): 6B boundary check only, cost 0.
        for fmt in [0u16, 4] {
            let [f0, f1] = fmt.to_be_bytes();
            let reserved: [u8; 16] = [0, 3, 0, 0, 0, 0, 0, 10, 0, 10, 0, 10, 0, 20, f0, f1];
            let rhdr: &[u8; 10] = reserved.first_chunk::<10>().unwrap_or(&[0; 10]);
            let (ok, rem) = anchor_fmt3_devices(&reserved, rhdr, 1);
            assert!(ok);
            assert_eq!(rem, 1);
            let (ok, rem) = anchor_fmt3_devices(&reserved[..15], rhdr, 10);
            assert!(!ok);
            assert_eq!(rem, 10);
        }
    }
}

#[cfg(test)]
mod adr0493_tests {
    use super::*;

    #[test]
    fn adr0493_i1_anchor_fmt3_variation_and_mixed_hinting_devices() {
        // 1. Both x_off and y_off point to distinct VariationIndex (0x8000): 6B check only, cost 0.
        #[rustfmt::skip]
        let both_var: [u8; 22] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 16,
            0, 0, 0, 1, 0x80, 0x00,
            0, 2, 0, 3, 0x80, 0x00,
        ];
        let hdr: &[u8; 10] = both_var.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&both_var, hdr, 1);
        assert!(ok);
        assert_eq!(rem, 1);
        // Truncated y VariationIndex (< 6B) must still fail cleanly without budget deduction.
        let (ok, rem) = anchor_fmt3_devices(&both_var[..21], hdr, 10);
        assert!(!ok);
        assert_eq!(rem, 10);

        // 2. x_off = VariationIndex (0x8000), y_off = hinting Device fmt=1 (cost 8B).
        #[rustfmt::skip]
        let var_then_dev: [u8; 24] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 16,
            0, 0, 0, 1, 0x80, 0x00,
            0, 10, 0, 12, 0, 1, 0x12, 0x34,
        ];
        let hdr_vd: &[u8; 10] = var_then_dev.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&var_then_dev, hdr_vd, 9);
        assert!(ok);
        assert_eq!(rem, 1);
        let (ok, rem) = anchor_fmt3_devices(&var_then_dev, hdr_vd, 8);
        assert!(!ok);
        assert_eq!(rem, 0);
        let (ok, _) = anchor_fmt3_devices(&var_then_dev[..23], hdr_vd, 100);
        assert!(!ok);

        // 3. x_off = hinting Device fmt=2 (start=10, end=12 -> needed=8B), y_off = VariationIndex (0x8000).
        #[rustfmt::skip]
        let dev_then_var: [u8; 24] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 18,
            0, 10, 0, 12, 0, 2, 0x12, 0x34,
            0, 1, 0, 2, 0x80, 0x00,
        ];
        let hdr_dv: &[u8; 10] = dev_then_var.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&dev_then_var, hdr_dv, 9);
        assert!(ok);
        assert_eq!(rem, 1);
        let (ok, _) = anchor_fmt3_devices(&dev_then_var[..23], hdr_dv, 100);
        assert!(!ok);

        // 4. u16::MAX y_off past slice end must return (false, rem).
        #[rustfmt::skip]
        let max_off: [u8; 16] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0xFF, 0xFF,
            0, 0, 0, 1, 0x80, 0x00,
        ];
        let hdr_max: &[u8; 10] = max_off.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&max_off, hdr_max, 50);
        assert!(!ok);
        assert_eq!(rem, 50);

        // 5. same_xy (x_off == y_off != 0): VariationIndex (cost 0) and hinting Device fmt=3 (deducts twice).
        #[rustfmt::skip]
        let same_var: [u8; 16] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 10,
            0, 1, 0, 2, 0x80, 0x00,
        ];
        let hdr_sv: &[u8; 10] = same_var.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&same_var, hdr_sv, 1);
        assert!(ok);
        assert_eq!(rem, 1);

        // Device fmt=3 (8-bit deltas): start=10, end=12 (3ppem -> 2 words = 4B + 6B = 10B).
        // Shared x_off == y_off must deduct 10 twice (20 total).
        #[rustfmt::skip]
        let same_fmt3: [u8; 20] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 10,
            0, 10, 0, 12, 0, 3, 1, 2, 3, 0,
        ];
        let hdr_sf3: &[u8; 10] = same_fmt3.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&same_fmt3, hdr_sf3, 21);
        assert!(ok);
        assert_eq!(rem, 1);
        let (ok, rem) = anchor_fmt3_devices(&same_fmt3, hdr_sf3, 20);
        assert!(!ok);
        assert_eq!(rem, 0);
        let (ok, _) = anchor_fmt3_devices(&same_fmt3[..19], hdr_sf3, 100);
        assert!(!ok);

        // 6. Truncated x_off (< 6B) must fail without budget deduction.
        let hdr_tx: &[u8; 10] = same_var.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&same_var[..15], hdr_tx, 10);
        assert!(!ok);
        assert_eq!(rem, 10);

        // 7. Reserved formats (0, 4, 0xFFFF): 6B boundary check only, cost 0.
        for fmt in [0u16, 4, 0xFFFF] {
            let [f0, f1] = fmt.to_be_bytes();
            let reserved: [u8; 16] = [0, 3, 0, 0, 0, 0, 0, 10, 0, 10, 0, 10, 0, 20, f0, f1];
            let hdr_r: &[u8; 10] = reserved.first_chunk::<10>().unwrap_or(&[0; 10]);
            let (ok, rem) = anchor_fmt3_devices(&reserved, hdr_r, 1);
            assert!(ok, "reserved fmt={fmt:#x} must pass with 6B");
            assert_eq!(rem, 1);
            let (ok, rem) = anchor_fmt3_devices(&reserved[..15], hdr_r, 10);
            assert!(!ok, "reserved fmt={fmt:#x} < 6B must fail");
            assert_eq!(rem, 10);
        }

        // 8. x_off = VariationIndex (0x8000), y_off = out-of-bounds: fails without budget deduction.
        #[rustfmt::skip]
        let var_oob_y: [u8; 16] = [
            0, 3, 0, 0, 0, 0, 0, 10, 0, 40,
            0, 0, 0, 1, 0x80, 0x00,
        ];
        let hdr_vy: &[u8; 10] = var_oob_y.first_chunk::<10>().unwrap_or(&[0; 10]);
        let (ok, rem) = anchor_fmt3_devices(&var_oob_y, hdr_vy, 50);
        assert!(!ok);
        assert_eq!(rem, 50);
    }

    #[test]
    fn adr0494_i1_pair_pos_and_mark_fmt1_budget_parity() {
        // 1. PairPos fmt 1: < 10 bytes must fail without deducting budget.
        let short_pair1 = [0u8, 1, 0, 4, 0, 4, 0, 4, 0];
        let mut rem = 50usize;
        assert!(!subtable_body(&short_pair1, gpos::PAIR, true, &mut rem));
        assert_eq!(rem, 50);

        // PairPos fmt 1 with 1 PairSet (off = 12), 1 PairValueRecord (vf1 = 0x0004 = 2B, vf2 = 0 -> stride = 4B).
        // Cost: off_len (2) + pair_value_count (1) * stride (4) = 6.
        #[rustfmt::skip]
        let valid_pair1: [u8; 18] = [
            0, 1, 0, 0, 0, 4, 0, 0, 0, 1, // fmt=1, cov=0, vf1=4, vf2=0, pairSetCount=1
            0, 12,                        // pairSetOffsets[0] = 12
            0, 1, 0, 5, 0, 10,            // PairSet: pairValueCount=1, secondGlyph=5, xAdv=-? (10)
        ];
        let mut rem = 10usize;
        assert!(subtable_body(&valid_pair1, gpos::PAIR, true, &mut rem));
        assert_eq!(rem, 4);
        let mut rem = 5usize;
        assert!(!subtable_body(&valid_pair1, gpos::PAIR, true, &mut rem));
        assert_eq!(rem, 0);

        // 2. PairPos fmt 2 with cd1 == cd2 != 0 must deduct class_bytes_cost TWICE,
        // matching cd1 != cd2 pointing to identical ClassDef bytes.
        // ClassDef fmt 1 at offset 16: fmt=1(2B), start=1(2B), count=2(2B), classes=[1, 2](4B) -> class_bytes_cost = 4B.
        #[rustfmt::skip]
        let pair2_shared: [u8; 26] = [
            0, 2, 0, 0, 0, 0, 0, 0, // fmt=2, cov=0, vf1=0, vf2=0
            0, 16, 0, 16,           // cd1=16, cd2=16
            0, 0, 0, 0,             // c1=0, c2=0 (matrix len=0)
            0, 1, 0, 1, 0, 2, 0, 1, 0, 2,
        ];
        #[rustfmt::skip]
        let pair2_distinct: [u8; 36] = [
            0, 2, 0, 0, 0, 0, 0, 0, // fmt=2, cov=0, vf1=0, vf2=0
            0, 16, 0, 26,           // cd1=16, cd2=26
            0, 0, 0, 0,             // c1=0, c2=0 (matrix len=0)
            0, 1, 0, 1, 0, 2, 0, 1, 0, 2,
            0, 1, 0, 1, 0, 2, 0, 1, 0, 2,
        ];
        for start_rem in [0usize, 4, 7, 8, 20] {
            let mut r_shared = start_rem;
            let mut r_distinct = start_rem;
            let ok_s = subtable_body(&pair2_shared, gpos::PAIR, true, &mut r_shared);
            let ok_d = subtable_body(&pair2_distinct, gpos::PAIR, true, &mut r_distinct);
            assert_eq!(ok_s, ok_d, "start_rem={start_rem}");
            assert_eq!(r_shared, r_distinct, "start_rem={start_rem}");
        }

        // 3. MARK_* fmt 1 truncated (< 12 bytes) returns false with untouched rem.
        #[rustfmt::skip]
        let short_mark_cov1: [u8; 10] = [
            0, 1, 0, 4,       // fmt=1, cov1_off=4
            0, 1, 0, 1, 0, 5, // Coverage fmt 1: count=1, glyph=5 (cost=2B)
        ];
        let mut rem = 10usize;
        assert!(!subtable_body(
            &short_mark_cov1,
            gpos::MARK_BASE,
            true,
            &mut rem
        ));
        assert_eq!(rem, 10);

        // MARK_BASE fmt 1 (>= 12 bytes) with valid cov1 (cost=2B) and OOB cov2 deducts cov1 cost.
        #[rustfmt::skip]
        let bad_cov2_mark: [u8; 18] = [
            0, 1, 0, 12, 0, 99, 0, 0, 0, 0, 0, 0, // fmt=1, cov1=12, cov2=99 (OOB)
            0, 1, 0, 1, 0, 5,                     // cov1: fmt=1, count=1, glyph=5 (cost=2B)
        ];
        let mut rem = 10usize;
        assert!(!subtable_body(
            &bad_cov2_mark,
            gpos::MARK_BASE,
            true,
            &mut rem
        ));
        assert_eq!(rem, 8);

        // Valid MARK_BASE fmt 1 (>= 12 bytes) with cov1 and cov2 and empty mark/base arrays.
        #[rustfmt::skip]
        let valid_mark_base: [u8; 22] = [
            0, 1, 0, 12, 0, 18, 0, 0, 0, 0, 0, 0, // fmt=1, cov1=12, cov2=18, classCount=0
            0, 1, 0, 1, 0, 5,                     // cov1: fmt=1, count=1, glyph=5 (cost=2B)
            0, 1, 0, 0,                           // cov2: fmt=1, count=0 (cost=0B)
        ];
        let mut rem = 10usize;
        assert!(subtable_body(
            &valid_mark_base,
            gpos::MARK_BASE,
            true,
            &mut rem
        ));
        assert_eq!(rem, 8);
    }

    #[test]
    fn adr0495_i2_class_bytes_cost_and_lookup_bytes_boundary_parity() {
        // 1. class_bytes_cost across formats 1..=4 and < 6 byte boundaries.
        assert!(matches!(class_bytes_cost(&[]), Cost::Invalid));
        assert!(matches!(class_bytes_cost(&[0, 1, 0, 0, 0]), Cost::Invalid));
        assert!(matches!(
            class_bytes_cost(&[0, 1, 0, 5, 0, 2, 0, 1, 0, 2]),
            Cost::Bytes(4)
        ));
        assert!(matches!(class_bytes_cost(&[0, 2, 0, 0]), Cost::Bytes(0)));
        assert!(matches!(class_bytes_cost(&[0, 2, 0, 1]), Cost::Invalid));
        assert!(matches!(class_bytes_cost(&[0, 2, 0, 0, 0]), Cost::Bytes(0)));
        assert!(matches!(class_bytes_cost(&[0, 3, 0, 0, 0]), Cost::Invalid));
        assert!(matches!(class_bytes_cost(&[0, 4, 0, 0, 0]), Cost::Bytes(0)));
        assert!(matches!(class_bytes_cost(&[0, 9]), Cost::Unknown));

        // 2. lookup_bytes with USE_MARK_FILTERING_SET (0x0010): requires 2 extra trailing bytes.
        let mut visited = 0usize;
        let mut rem = 100usize;
        let lk_ok = [0, 1, 0, 0x10, 0, 0, 0, 3]; // type=1, flag=0x10, count=0, markSet=3
        assert!(lookup_bytes(&lk_ok, false, &mut visited, &mut rem));
        assert_eq!(rem, 100);
        let lk_short = [0, 1, 0, 0x10, 0, 0, 0];
        assert!(!lookup_bytes(&lk_short, false, &mut visited, &mut rem));

        // 3. marks_fmt1: Anchor fmt 1 (6B), unknown fmt < 6B, and base matrix cost.
        #[rustfmt::skip]
        let mark_base_anchors: [u8; 34] = [
            0, 1, 0, 0, 0, 0, 0, 1, 0, 12, 0, 28, // fmt=1, classCount=1, marks=12, base=28
            0, 1,                                 // markCount=1
            0, 0, 0, 6,                           // class=0, anchorOff=6 -> m+6 = 18
            0, 1, 0, 10, 0, 20,                   // Anchor fmt 1 (6B)
            0, 0, 0, 0,                           // pad
            0, 1, 0, 0, 0, 0,                     // BaseArray: baseCount=1, one 2B record at 30..32
        ];
        let hdr = mark_base_anchors.first_chunk::<12>().unwrap_or(&[0; 12]);
        let mut rem = 20usize;
        assert!(marks_fmt1(
            &mark_base_anchors,
            gpos::MARK_BASE,
            hdr,
            false,
            &mut rem
        ));
        // Cost: marks rows (4B) + BaseArray (2B) = 6B -> rem = 14
        assert_eq!(rem, 14);

        // Unknown anchor format (4) with 2 bytes (< 6B) must still pass in marks_fmt1.
        #[rustfmt::skip]
        let mark_unknown_short: [u8; 20] = [
            0, 1, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0, // marks=12, base=0
            0, 1, 0, 0, 0, 6,                    // markCount=1, anchorOff=6 -> m+6 = 18
            0, 4,                                // Anchor fmt 4 (2B)
        ];
        let hdr_u = mark_unknown_short.first_chunk::<12>().unwrap_or(&[0; 12]);
        let mut rem = 20usize;
        assert!(marks_fmt1(
            &mark_unknown_short,
            gpos::MARK_BASE,
            hdr_u,
            false,
            &mut rem
        ));
        assert_eq!(rem, 16);

        // Truncated Anchor fmt 1 (5 bytes < 6B) must fail after deducting mark rows (4B).
        let mark_trunc_fmt1: [u8; 23] = [
            0, 1, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0, 0, 1, 0, 0, 0, 6, 0, 1, 0, 10, 0,
        ];
        let hdr_t = mark_trunc_fmt1.first_chunk::<12>().unwrap_or(&[0; 12]);
        let mut rem = 20usize;
        assert!(!marks_fmt1(
            &mark_trunc_fmt1,
            gpos::MARK_BASE,
            hdr_t,
            false,
            &mut rem
        ));
        assert_eq!(rem, 16);

        // Anchor fmt 2 requires d.len() >= 8; 7 bytes fails and 8 bytes passes.
        #[rustfmt::skip]
        let mark_fmt2_short: [u8; 25] = [
            0, 1, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0, // marks=12, base=0
            0, 1, 0, 0, 0, 6,                    // markCount=1, anchorOff=6 -> m+6 = 18
            0, 2, 0, 10, 0, 20, 0,               // Anchor fmt 2 (7B < 8B)
        ];
        let hdr_f2s = mark_fmt2_short.first_chunk::<12>().unwrap_or(&[0; 12]);
        let mut rem = 20usize;
        assert!(!marks_fmt1(
            &mark_fmt2_short,
            gpos::MARK_BASE,
            hdr_f2s,
            false,
            &mut rem
        ));
        assert_eq!(rem, 16);

        #[rustfmt::skip]
        let mark_fmt2_ok: [u8; 26] = [
            0, 1, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0, // marks=12, base=0
            0, 1, 0, 0, 0, 6,                    // markCount=1, anchorOff=6 -> m+6 = 18
            0, 2, 0, 10, 0, 20, 0, 3,            // Anchor fmt 2 (8B)
        ];
        let hdr_f2o = mark_fmt2_ok.first_chunk::<12>().unwrap_or(&[0; 12]);
        let mut rem = 20usize;
        assert!(marks_fmt1(
            &mark_fmt2_ok,
            gpos::MARK_BASE,
            hdr_f2o,
            false,
            &mut rem
        ));
        assert_eq!(rem, 16);

        // 4. gpos::PAIR fmt 1 and fmt 2 split_first_chunk boundaries and budgets.
        let pair_f1_short = [0u8, 1, 0, 0, 0, 0, 0, 0, 0]; // 9B < 10B
        let mut rem = 20usize;
        assert!(!subtable_body_const::<true, { gpos::PAIR }>(
            &pair_f1_short,
            &mut rem
        ));
        assert_eq!(rem, 20);

        #[rustfmt::skip]
        let pair_f1_trunc_set: [u8; 13] = [
            0, 1, 0, 0, 0, 0, 0, 0, 0, 1, // fmt=1, cov=0, f1=0, f2=0, pairSetCount=1
            0, 12,                        // pairSetOffsets[0] = 12
            0,                            // PairSet truncated (< 2B)
        ];
        let mut rem = 20usize;
        assert!(!subtable_body_const::<true, { gpos::PAIR }>(
            &pair_f1_trunc_set,
            &mut rem
        ));
        assert_eq!(rem, 18);

        #[rustfmt::skip]
        let pair_f1_ok: [u8; 16] = [
            0, 1, 0, 0, 0, 0, 0, 0, 0, 1, // fmt=1, cov=0, f1=0, f2=0, pairSetCount=1
            0, 12,                        // pairSetOffsets[0] = 12 (2B)
            0, 1, 0, 5,                   // PairSet: count=1, glyph=5 (stride=2 -> 2B)
        ];
        let mut rem = 20usize;
        assert!(subtable_body_const::<true, { gpos::PAIR }>(
            &pair_f1_ok,
            &mut rem
        ));
        assert_eq!(rem, 16);

        let pair_f2_short = [0u8, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0]; // 15B < 16B
        let mut rem = 20usize;
        assert!(!subtable_body_const::<true, { gpos::PAIR }>(
            &pair_f2_short,
            &mut rem
        ));
        assert_eq!(rem, 20);

        #[rustfmt::skip]
        let pair_f2_trunc_matrix: [u8; 17] = [
            0, 2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, // fmt=2, f1=1(2B), f2=0, c1=1, c2=1
            0,                                              // 1B < 2B
        ];
        let mut rem = 20usize;
        assert!(!subtable_body_const::<true, { gpos::PAIR }>(
            &pair_f2_trunc_matrix,
            &mut rem
        ));
        assert_eq!(rem, 20);

        #[rustfmt::skip]
        let pair_f2_ok: [u8; 18] = [
            0, 2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, // fmt=2, f1=1(2B), f2=0, c1=1, c2=1
            0, 10,                                          // 1*1*2B
        ];
        let mut rem = 20usize;
        assert!(subtable_body_const::<true, { gpos::PAIR }>(
            &pair_f2_ok,
            &mut rem
        ));
        assert_eq!(rem, 18);
    }

    #[test]
    fn adr0495_i3_anchor_fmt3_nonzero_device_offset_bytes() {
        // Every non-zero byte among offsets 6..10 must trigger device inspection.
        for pos in 6..10usize {
            let mut a3 = [0u8, 3, 0, 0, 0, 0, 0, 0, 0, 0];
            if let Some(slot) = a3.get_mut(pos) {
                *slot = 10; // out-of-bounds offset within anchor_fmt3
            }
            let mut rem = 50usize;
            assert!(!anchor_fmt3(&a3, &mut rem), "pos={pos} must fail OOB");
            assert_eq!(rem, 50);

            let mut mark_oob = [0u8; 28];
            if let Some(s) = mark_oob.get_mut(..12) {
                s.copy_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0]);
            }
            if let Some(s) = mark_oob.get_mut(12..18) {
                s.copy_from_slice(&[0, 1, 0, 0, 0, 6]);
            }
            if let Some(s) = mark_oob.get_mut(18..28) {
                s.copy_from_slice(&a3);
            }
            let hdr = mark_oob.first_chunk::<12>().unwrap_or(&[0; 12]);
            let mut rem = 50usize;
            assert!(
                !marks_fmt1(&mark_oob, gpos::MARK_BASE, hdr, false, &mut rem),
                "marks_fmt1 pos={pos} must fail OOB"
            );
            assert_eq!(rem, 46);
        }

        // All zero device offsets pass with zero device deduction.
        let a3_zero = [0u8, 3, 0, 10, 0, 20, 0, 0, 0, 0];
        let mut rem = 50usize;
        assert!(anchor_fmt3(&a3_zero, &mut rem));
        assert_eq!(rem, 50);

        let mut mark_zero = [0u8; 28];
        if let Some(s) = mark_zero.get_mut(..12) {
            s.copy_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0]);
        }
        if let Some(s) = mark_zero.get_mut(12..18) {
            s.copy_from_slice(&[0, 1, 0, 0, 0, 6]);
        }
        if let Some(s) = mark_zero.get_mut(18..28) {
            s.copy_from_slice(&a3_zero);
        }
        let hdr_zero = mark_zero.first_chunk::<12>().unwrap_or(&[0; 12]);
        let mut rem = 50usize;
        assert!(marks_fmt1(
            &mark_zero,
            gpos::MARK_BASE,
            hdr_zero,
            false,
            &mut rem
        ));
        assert_eq!(rem, 46);
    }

    #[test]
    fn adr0496_i3_marks_fmt1_anchor_length_boundaries_and_budget() {
        fn check_anchor_rem(
            anchor: &[u8],
            init_rem: usize,
            expected_ok: bool,
            expected_rem: usize,
        ) {
            let mut buf = [0u8; 40];
            buf[..18].copy_from_slice(&[
                0, 1, 0, 0, 0, 0, 0, 0, 0, 12, 0,
                0, // fmt=1, covs=0, class=0, marks=12, base=0
                0, 1, 0, 0, 0, 6, // markCount=1, class=0, anchorOff=6 -> m+6 = 18
            ]);
            let end = 18 + anchor.len();
            if let Some(slot) = buf.get_mut(18..end) {
                slot.copy_from_slice(anchor);
            }
            let data = buf.get(..end).unwrap_or(&[]);
            let hdr = data.first_chunk::<12>().unwrap_or(&[0; 12]);
            let mut rem = init_rem;
            assert_eq!(
                marks_fmt1(data, gpos::MARK_BASE, hdr, false, &mut rem),
                expected_ok
            );
            assert_eq!(rem, expected_rem);
        }

        fn check_anchor(anchor: &[u8], expected_ok: bool, expected_rem: usize) {
            check_anchor_rem(anchor, 40, expected_ok, expected_rem);
        }

        // Anchor fmt 1 (6B) at EOF and with >= 10B total must pass, deducting only mark row (4B).
        check_anchor(&[0, 1, 0, 10, 0, 20], true, 36);
        check_anchor(&[0, 1, 0, 10, 0, 20, 0, 0, 0, 0], true, 36);

        // Anchor fmt 2: 7B must fail, 8B and 10B must pass.
        check_anchor(&[0, 2, 0, 10, 0, 20, 0], false, 36);
        check_anchor(&[0, 2, 0, 10, 0, 20, 0, 1], true, 36);
        check_anchor(&[0, 2, 0, 10, 0, 20, 0, 1, 0, 0], true, 36);

        // Anchor fmt 3: 9B must fail, 10B zero device passes, non-zero OOB fails, valid/under-budget device.
        check_anchor(&[0, 3, 0, 10, 0, 20, 0, 0, 0], false, 36);
        check_anchor(&[0, 3, 0, 10, 0, 20, 0, 0, 0, 0], true, 36);
        check_anchor(&[0, 3, 0, 10, 0, 20, 0, 20, 0, 0], false, 36);
        // x_off=10 -> Device(start=10, end=11, fmt=1, delta=0): size = 8B (rem 40 -> 36 -> 28).
        let fmt3_with_dev = [0, 3, 0, 10, 0, 20, 0, 10, 0, 0, 0, 10, 0, 11, 0, 1, 0, 0];
        check_anchor(&fmt3_with_dev, true, 28);
        // Under-budget: mark row takes 4B (11 -> 7), Device needs 8B so take_rem drains rem -> 0.
        check_anchor_rem(&fmt3_with_dev, 11, false, 0);

        // Unknown anchor format (5) passes at both 2B and 10B.
        check_anchor(&[0, 5], true, 36);
        check_anchor(&[0, 5, 0, 0, 0, 0, 0, 0, 0, 0], true, 36);

        // Short (< 12 bytes) vs exact 12-byte MARK_BASE / MARK_MARK subtable in subtable_body_const.
        let short_hdr = [0u8, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut rem = 40usize;
        assert!(!subtable_body_const::<true, { gpos::MARK_BASE }>(
            &short_hdr, &mut rem
        ));
        assert!(!subtable_body_const::<true, { gpos::MARK_MARK }>(
            &short_hdr, &mut rem
        ));
        assert_eq!(rem, 40);

        let exact_hdr = [0u8, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(subtable_body_const::<true, { gpos::MARK_BASE }>(
            &exact_hdr, &mut rem
        ));
        assert!(subtable_body_const::<true, { gpos::MARK_MARK }>(
            &exact_hdr, &mut rem
        ));
        assert_eq!(rem, 40);
    }
}
