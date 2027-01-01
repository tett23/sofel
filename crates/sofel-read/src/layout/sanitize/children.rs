//! Nested references checked while loading a lookup subtable.
use super::super::{Coverage, counted, uint};
use super::target;
use crate::{be, gpos::ValueFormat};

#[derive(Clone, Copy)]
pub(super) struct Budget(pub(super) usize);
impl Budget {
    pub(super) fn new(bytes: usize) -> Self {
        Self(bytes.saturating_mul(64).clamp(16384, 0x3fffffff))
    }
    #[inline(always)]
    pub(super) fn take(&mut self, n: usize) -> bool {
        take_rem(&mut self.0, n)
    }
}

#[inline(always)]
pub(super) fn take_rem(rem: &mut usize, n: usize) -> bool {
    if *rem > n {
        *rem = rem.wrapping_sub(n);
        true
    } else {
        *rem = 0;
        false
    }
}

#[inline(always)]
fn covers_u16_rem(base: &[u8], offsets: &[u8], rem: &mut usize) -> bool {
    if !take_rem(rem, offsets.len()) {
        return false;
    }
    let mut prev_off = 0u16;
    let mut prev_cost = 0usize;
    for &[a, b] in offsets.as_chunks::<2>().0 {
        let off = u16::from_be_bytes([a, b]);
        if off == 0 {
            continue;
        }
        if off == prev_off {
            if !take_rem(rem, prev_cost) {
                return false;
            }
            continue;
        }
        let Some(d) = base.get(usize::from(off)..) else {
            return false;
        };
        match super::lookups::coverage_cost(d) {
            super::lookups::Cost::Invalid => return false,
            super::lookups::Cost::Unknown => {
                prev_off = off;
                prev_cost = 0;
            }
            super::lookups::Cost::Bytes(n) => {
                prev_off = off;
                prev_cost = n;
                if !take_rem(rem, n) {
                    return false;
                }
            }
        }
    }
    true
}

pub(super) fn covers(base: &[u8], offsets: &[u8], width: usize, rem: &mut usize) -> bool {
    let mut local = *rem;
    let ok = if width == 2 {
        covers_u16_rem(base, offsets, &mut local)
    } else {
        take_rem(&mut local, offsets.len())
            && offsets.chunks_exact(width).all(|chunk| {
                uint(chunk, 0, width).is_some_and(|off| {
                    target(base, off, |d| super::lookups::coverage_rem(d, &mut local))
                })
            })
    };
    *rem = local;
    ok
}

pub(super) fn visit_sets(
    base: &[u8],
    offsets: &[u8],
    set_w: usize,
    rule_w: usize,
    rem: &mut usize,
    mut inner: impl FnMut(&[u8], &mut usize) -> bool,
) -> bool {
    let mut local = *rem;
    let ok = 'check: {
        if !take_rem(&mut local, offsets.len()) {
            break 'check false;
        }
        if set_w == 2 && rule_w == 2 {
            for &[a, b] in offsets.as_chunks::<2>().0 {
                let off = u16::from_be_bytes([a, b]);
                if off == 0 {
                    continue;
                }
                let Some(set_data) = base.get(usize::from(off)..) else {
                    break 'check false;
                };
                let Some(&[rc0, rc1]) = set_data.first_chunk::<2>() else {
                    break 'check false;
                };
                let r_len = usize::from(u16::from_be_bytes([rc0, rc1])).saturating_mul(2);
                let Some(rule_offsets) = set_data.get(2..2usize.saturating_add(r_len)) else {
                    break 'check false;
                };
                if !take_rem(&mut local, r_len) {
                    break 'check false;
                }
                for &[ra, rb] in rule_offsets.as_chunks::<2>().0 {
                    let r_off = u16::from_be_bytes([ra, rb]);
                    if r_off != 0
                        && !set_data
                            .get(usize::from(r_off)..)
                            .is_some_and(|r_data| inner(r_data, &mut local))
                    {
                        break 'check false;
                    }
                }
            }
            break 'check true;
        }
        offsets.chunks_exact(set_w).all(|chunk| {
            uint(chunk, 0, set_w).is_some_and(|off| {
                target(base, off, |set_data| {
                    let Ok((_, rule_offsets)) = counted(set_data, 0, 2, rule_w) else {
                        return false;
                    };
                    take_rem(&mut local, rule_offsets.len())
                        && rule_offsets.chunks_exact(rule_w).all(|r_chunk| {
                            uint(r_chunk, 0, rule_w).is_some_and(|r_off| {
                                target(set_data, r_off, |r_data| inner(r_data, &mut local))
                            })
                        })
                })
            })
        })
    };
    *rem = local;
    ok
}

pub(super) fn rule_bytes_len(data: &[u8], width: usize) -> Option<usize> {
    let input_count = be::u16_at(data, 0)?;
    let lookup_count = be::u16_at(data, 2)?;
    let n = usize::from(input_count.saturating_sub(1)).checked_mul(width)?;
    let m = usize::from(lookup_count).checked_mul(4)?;
    let needed = n.checked_add(m)?.checked_add(4)?;
    (data.len() >= needed).then_some(n.saturating_add(m))
}

pub(super) fn chain_rule_lookups_len(data: &[u8], width: usize) -> Option<usize> {
    let bt_count = usize::from(be::u16_at(data, 0)?);
    let bt_bytes = bt_count.checked_mul(width)?;
    let at = bt_bytes.checked_add(2)?;
    let in_count = be::u16_at(data, at)?;
    let in_bytes = usize::from(in_count.saturating_sub(1)).checked_mul(width)?;
    let at = at.checked_add(2)?.checked_add(in_bytes)?;
    let la_count = usize::from(be::u16_at(data, at)?);
    let la_bytes = la_count.checked_mul(width)?;
    let at = at.checked_add(2)?.checked_add(la_bytes)?;
    let rec_count = usize::from(be::u16_at(data, at)?);
    let rec_bytes = rec_count.checked_mul(4)?;
    let end = at.checked_add(2)?.checked_add(rec_bytes)?;
    (data.len() >= end).then_some(rec_bytes)
}

pub(super) fn ligature_components_len(data: &[u8], width: usize) -> Option<usize> {
    let header = width.checked_add(2)?;
    if data.len() < header {
        return None;
    }
    let count = be::u16_at(data, width)?;
    let n = usize::from(count.saturating_sub(1)).checked_mul(width)?;
    let end = header.checked_add(n)?;
    (data.len() >= end).then_some(n)
}

/// Charges half the covered glyph population for `SingleSubst` formats 1/3
/// and `SinglePos` formats 1/3 (HarfBuzz `get_population() >> 1`). An
/// invalid, null, or out-of-range `Coverage` falls back to `Coverage::empty()`
/// (format 0), which yields `NOT_COVERED` (`u32::MAX`) and exhausts the
/// budget (root ADR 0238).
pub(super) fn single_coverage_budget(
    data: &[u8],
    cw: usize,
    extra_take: usize,
    rem: &mut usize,
) -> bool {
    let mut local = *rem;
    let offset = if cw == 2 {
        data.get(2..4)
            .and_then(|s| s.first_chunk::<2>())
            .map_or(0usize, |&b| usize::from(u16::from_be_bytes(b)))
    } else {
        be::to_usize(uint(data, 2, cw).unwrap_or(0))
    };
    let cov_opt = (offset != 0)
        .then(|| data.get(offset..))
        .flatten()
        .and_then(|d| {
            let &[f0, f1] = d.first_chunk::<2>()?;
            match u16::from_be_bytes([f0, f1]) {
                1 => {
                    let &[_, _, c0, c1] = d.first_chunk::<4>()?;
                    let n16 = u16::from_be_bytes([c0, c1]);
                    let rec_len = usize::from(n16).saturating_mul(2);
                    (d.len().saturating_sub(4) >= rec_len).then_some((rec_len, u32::from(n16)))
                }
                2 => {
                    let &[_, _, c0, c1] = d.first_chunk::<4>()?;
                    let n = usize::from(u16::from_be_bytes([c0, c1]));
                    let rec_len = n.saturating_mul(6);
                    let recs = d.get(4..4usize.saturating_add(rec_len))?;
                    if rec_len >= local {
                        return Some((rec_len, 0));
                    }
                    let pop =
                        recs.as_chunks::<6>()
                            .0
                            .iter()
                            .fold(0u32, |acc, &[a, b, c, d, ..]| {
                                let first = u16::from_be_bytes([a, b]);
                                let last = u16::from_be_bytes([c, d]);
                                if first <= last {
                                    acc.saturating_add(
                                        u32::from(last.wrapping_sub(first)).saturating_add(1),
                                    )
                                } else {
                                    acc
                                }
                            });
                    Some((rec_len, pop))
                }
                3 | 4 => Coverage::new(d).ok().map(|cov| {
                    let rec_len = cov.records_bytes().len();
                    let pop = if cov.format() == 3 {
                        u32::try_from(cov.num_records()).unwrap_or(u32::MAX)
                    } else {
                        cov.ranges().fold(0u32, |n, (first, last)| {
                            n.saturating_add(last.0.saturating_sub(first.0).saturating_add(1))
                        })
                    };
                    (rec_len, pop)
                }),
                _ => None,
            }
        });
    let (rec_len, population) = cov_opt.unwrap_or((0, u32::MAX));
    if rec_len >= local {
        return false;
    }
    let ok = take_rem(&mut local, be::to_usize(population >> 1))
        && (extra_take == 0 || take_rem(&mut local, extra_take))
        && take_rem(&mut local, rec_len);
    *rem = local;
    ok
}

pub(super) fn context_body(data: &[u8], fmt: u16, rem: &mut usize) -> Option<bool> {
    match fmt {
        1 | 4 => {
            let (cw, w_set, w_val) = if fmt == 1 {
                (2usize, 2usize, 2usize)
            } else {
                (4, 3, 3)
            };
            let at = cw.saturating_add(2);
            if data.len() < at {
                return Some(false);
            }
            let Ok((_, offsets)) = counted(data, at, w_set, w_set) else {
                return Some(false);
            };
            Some(visit_sets(data, offsets, w_set, 2, rem, |r, b| {
                rule_bytes_len(r, w_val).is_some_and(|n| take_rem(b, n))
            }))
        }
        2 | 5 => {
            let (cw, w_set, w_rule) = if fmt == 2 {
                (2usize, 2usize, 2usize)
            } else {
                (4, 3, 3)
            };
            let at = cw.saturating_mul(2).saturating_add(2);
            if data.len() < at {
                return Some(false);
            }
            let Ok((_, offsets)) = counted(data, at, w_set, w_set) else {
                return Some(false);
            };
            Some(visit_sets(data, offsets, w_set, w_rule, rem, |r, b| {
                rule_bytes_len(r, 2).is_some_and(|n| take_rem(b, n))
            }))
        }
        3 | 6 => {
            let width = if fmt == 3 { 2usize } else { 3 };
            let (Some(glyphs), Some(lookups)) = (be::u16_at(data, 2), be::u16_at(data, 4)) else {
                return Some(false);
            };
            if glyphs == 0 {
                return Some(false);
            }
            let n = usize::from(glyphs).saturating_mul(width);
            let m = usize::from(lookups).saturating_mul(4);
            let Some(offsets) = be::slice_at(data, 6, n) else {
                return Some(false);
            };
            if be::slice_at(data, n.saturating_add(6), m).is_none() {
                return Some(false);
            }
            let mut local = *rem;
            let ok = covers(data, offsets, width, &mut local) && take_rem(&mut local, m);
            *rem = local;
            Some(ok)
        }
        _ => None,
    }
}

pub(super) fn chain_body(data: &[u8], fmt: u16, rem: &mut usize) -> Option<bool> {
    match fmt {
        1 | 4 => {
            let (cw, w) = if fmt == 1 { (2usize, 2usize) } else { (4, 3) };
            let at = cw.saturating_add(2);
            if data.len() < at {
                return Some(false);
            }
            let Ok((_, offsets)) = counted(data, at, w, w) else {
                return Some(false);
            };
            Some(visit_sets(data, offsets, w, w, rem, |r, b| {
                chain_rule_lookups_len(r, w).is_some_and(|n| take_rem(b, n))
            }))
        }
        2 | 5 => {
            let (cw, w) = if fmt == 2 { (2usize, 2usize) } else { (4, 3) };
            let at = cw.saturating_mul(4).saturating_add(2);
            if data.len() < at {
                return Some(false);
            }
            let Ok((_, offsets)) = counted(data, at, 2, w) else {
                return Some(false);
            };
            Some(visit_sets(data, offsets, w, w, rem, |r, b| {
                chain_rule_lookups_len(r, 2).is_some_and(|n| take_rem(b, n))
            }))
        }
        3 => {
            let Some((&[_, _, b0, b1], rest)) = data.split_first_chunk::<4>() else {
                return Some(false);
            };
            let bt_len = usize::from(u16::from_be_bytes([b0, b1])).saturating_mul(2);
            let Some((backtrack, rest)) = rest.split_at_checked(bt_len) else {
                return Some(false);
            };
            let Some((&[i0, i1], rest)) = rest.split_first_chunk::<2>() else {
                return Some(false);
            };
            let in_count = u16::from_be_bytes([i0, i1]);
            if in_count == 0 {
                return Some(false);
            }
            let in_len = usize::from(in_count).saturating_mul(2);
            let Some((input, rest)) = rest.split_at_checked(in_len) else {
                return Some(false);
            };
            let Some((&[l0, l1], rest)) = rest.split_first_chunk::<2>() else {
                return Some(false);
            };
            let la_len = usize::from(u16::from_be_bytes([l0, l1])).saturating_mul(2);
            let Some((lookahead, rest)) = rest.split_at_checked(la_len) else {
                return Some(false);
            };
            let Some((&[r0, r1], rest)) = rest.split_first_chunk::<2>() else {
                return Some(false);
            };
            let rec_len = usize::from(u16::from_be_bytes([r0, r1])).saturating_mul(4);
            if rest.len() < rec_len {
                return Some(false);
            }
            let mut local = *rem;
            let ok = (backtrack.is_empty() || covers_u16_rem(data, backtrack, &mut local))
                && covers_u16_rem(data, input, &mut local)
                && (lookahead.is_empty() || covers_u16_rem(data, lookahead, &mut local))
                && take_rem(&mut local, rec_len);
            *rem = local;
            Some(ok)
        }
        _ => None,
    }
}

pub(super) fn single_value_size(data: &[u8], at: usize) -> usize {
    ValueFormat(be::u16_at(data, at).unwrap_or(0)).size()
}

#[cfg(test)]
mod adr0473_tests {
    use super::*;

    #[test]
    fn adr0473_i2_covers_u16_rem_budget_dedup_null_and_exhaustion() {
        // Coverage1 with 2 glyphs at offset 12 -> Cost::Bytes(4)
        // Unknown Coverage format 9 at offset 20
        let mut base = [0u8; 22];
        if let Some(s) = base.get_mut(12..20) {
            s.copy_from_slice(&[0, 1, 0, 2, 0, 10, 0, 20]);
        }
        if let Some(s) = base.get_mut(20..22) {
            s.copy_from_slice(&[0, 9]);
        }

        // Offsets: [0 (null), 12 (cost 4), 12 (dedup cost 4), 20 (unknown cost 0)] = 8 bytes
        let offsets = [0, 0, 0, 12, 0, 12, 0, 20];
        let mut b = Budget(17);
        assert!(covers(&base, &offsets, 2, &mut b.0));
        // 17 - 8 (offsets.len()) - 4 - 4 - 0 = 1
        assert_eq!(b.0, 1);

        // Exact exhaustion on repeated offset cost
        let mut b_exhaust = Budget(16);
        assert!(!covers(&base, &offsets, 2, &mut b_exhaust.0));
        assert_eq!(b_exhaust.0, 0);

        // Out-of-bounds offset fails immediately
        let mut b_oob = Budget(100);
        assert!(!covers(&base, &[0, 200], 2, &mut b_oob.0));
    }

    #[test]
    fn adr0473_i2_chain_body_fmt3_slices_and_budget() {
        // ChainContext fmt 3:
        // bt=0, in=1 (off 16 -> cov1(1 glyph, cost 2)), la=0, rec=1 (4 bytes)
        let full: [u8; 22] = [
            0, 3, // fmt 3
            0, 0, // bt = 0
            0, 1, 0, 16, // in = 1, off 16
            0, 0, // la = 0
            0, 1, 0, 0, 0, 0, // rec = 1 (4 bytes)
            0, 1, 0, 1, 0, 5, // cov1(1 glyph = 5), cost 2
        ];

        let mut b = Budget(10);
        // 10 - 2 (in_offsets) - 2 (cov1) - 4 (rec_len) = 2 > 0
        assert_eq!(chain_body(&full, 3, &mut b.0), Some(true));
        assert_eq!(b.0, 2);

        // Budget 8 exhausts at rec_len (8 - 2 - 2 - 4 = 0 -> false)
        let mut b_tight = Budget(8);
        assert_eq!(chain_body(&full, 3, &mut b_tight.0), Some(false));
        assert_eq!(b_tight.0, 0);

        // inputCount == 0 fails
        let zero_input = [0, 3, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut b_zero = Budget(100);
        assert_eq!(chain_body(&zero_input, 3, &mut b_zero.0), Some(false));
    }
}
