//! Common layout records checked when HarfBuzz opens GSUB or GPOS.
use super::children::{Budget, take_rem};
use crate::be::u16_at;

struct Records<'a> {
    bytes: &'a [u8],
    base: &'a [u8],
}

impl<'a> Records<'a> {
    fn read(base: &'a [u8], at: usize) -> Option<Self> {
        let count = usize::from(u16_at(base, at)?);
        Some(Self {
            bytes: crate::be::slice_at(base, at.checked_add(2)?, count.checked_mul(6)?)?,
            base,
        })
    }

    fn visit(&self, mut check: impl FnMut(u32, &[u8]) -> bool) -> bool {
        self.bytes
            .as_chunks::<6>()
            .0
            .iter()
            .all(|&[t0, t1, t2, t3, o0, o1]| {
                let offset = u16::from_be_bytes([o0, o1]);
                offset == 0
                    || self
                        .base
                        .get(usize::from(offset)..)
                        .is_some_and(|target| check(u32::from_be_bytes([t0, t1, t2, t3]), target))
            })
    }
}

#[inline(always)]
fn take_array(data: &[u8], at: usize, stride: usize, rem: &mut usize) -> bool {
    let Some(n) = u16_at(data, at) else {
        return false;
    };
    let bytes = stride.saturating_mul(usize::from(n));
    crate::be::slice_at(data, at.saturating_add(2), bytes).is_some() && take_rem(rem, bytes)
}

#[inline(always)]
fn lang_sys(data: &[u8], rem: &mut usize) -> bool {
    take_array(data, 4, 2, rem)
}

pub(super) fn scripts(data: &[u8], budget: &mut Budget) -> bool {
    let mut rem = budget.0;
    let ok = Records::read(data, 0).is_some_and(|records| {
        take_rem(&mut rem, records.bytes.len())
            && records.visit(|_, script| {
                let Some(default) = u16_at(script, 0) else {
                    return false;
                };
                (default == 0
                    || script
                        .get(usize::from(default)..)
                        .is_some_and(|d| lang_sys(d, &mut rem)))
                    && Records::read(script, 2).is_some_and(|langs| {
                        take_rem(&mut rem, langs.bytes.len())
                            && langs.visit(|_, lang| lang_sys(lang, &mut rem))
                    })
            })
    });
    budget.0 = rem;
    ok
}

#[inline(always)]
fn feature_rem(tag: u32, data: &[u8], rem: &mut usize) -> bool {
    let Some(offset) = u16_at(data, 0) else {
        return false;
    };
    if !take_array(data, 2, 2, rem) {
        return false;
    }
    if offset == 0 {
        return true;
    }
    const SIZE: u32 = u32::from_be_bytes(*b"size");
    const SS: u32 = u32::from_be_bytes([0, 0, b's', b's']);
    const CV: u32 = u32::from_be_bytes([0, 0, b'c', b'v']);
    let params = data.get(usize::from(offset)..).unwrap_or_default();
    if tag == SIZE {
        let (Some(design), Some(family), Some(name), Some(start), Some(end)) = (
            u16_at(params, 0),
            u16_at(params, 2),
            u16_at(params, 4),
            u16_at(params, 6),
            u16_at(params, 8),
        ) else {
            return false;
        };
        design != 0
            && ((family, name, start, end) == (0, 0, 0, 0)
                || ((start..=end).contains(&design) && (256..=32767).contains(&name)))
    } else if (tag >> 16) == SS {
        params.len() >= 4
    } else if (tag >> 16) == CV {
        take_array(params, 12, 3, rem)
    } else {
        true
    }
}

pub(super) fn feature(tag: u32, data: &[u8], budget: &mut Budget) -> bool {
    feature_rem(tag, data, &mut budget.0)
}

pub(super) fn features(data: &[u8], budget: &mut Budget) -> bool {
    let mut rem = budget.0;
    let ok = Records::read(data, 0).is_some_and(|records| {
        take_rem(&mut rem, records.bytes.len())
            && records.visit(|tag, data| feature_rem(tag, data, &mut rem))
    });
    budget.0 = rem;
    ok
}
