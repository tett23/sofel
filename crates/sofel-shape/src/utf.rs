//! Decoding text as HarfBuzz's `hb_buffer_add_utf*` does
//! (`src/hb-utf.hh`): one replacement character for each ill-formed
//! code unit (UTF-8 and UTF-16) or value (UTF-32), forward and backward.
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-utf.hh`, MIT; see
//! THIRD_PARTY_NOTICES.md.

/// A text encoding: how to read one character forward or backward.
pub(crate) trait Utf {
    /// A code unit.
    type Unit: Copy;
    /// The character at the start of `text` and the number of units it
    /// takes (at least 1); `None` for empty text.
    fn next(text: &[Self::Unit], replacement: u32) -> Option<(u32, usize)>;
    /// The character at the end of `text` and the number of units it
    /// takes (at least 1); `None` for empty text.
    fn prev(text: &[Self::Unit], replacement: u32) -> Option<(u32, usize)>;
    /// Decodes a prefix of `text` into `cps`/`clusters`, returning
    /// `(units_consumed, items_written)`.
    #[inline]
    fn add_chunk(
        text: &[Self::Unit],
        replacement: u32,
        cps: &mut [u32],
        clusters: &mut [u32],
        base_cluster: usize,
    ) -> (usize, usize) {
        let avail = cps.len().min(clusters.len());
        let (Some(dst_cp), Some(dst_cl)) = (cps.get_mut(..avail), clusters.get_mut(..avail)) else {
            return (0, 0);
        };
        let mut units = 0usize;
        let mut count = 0usize;
        for (cp, cl) in dst_cp.iter_mut().zip(dst_cl.iter_mut()) {
            let Some((u, n)) = text.get(units..).and_then(|t| Self::next(t, replacement)) else {
                break;
            };
            *cp = u;
            *cl = u32::try_from(base_cluster.wrapping_add(units)).unwrap_or(u32::MAX);
            units = units.wrapping_add(n);
            count = count.wrapping_add(1);
        }
        (units, count)
    }
    /// Decodes up to `dst.len()` characters from `text` into `dst`, returning
    /// the number of characters written.
    #[inline]
    fn add_context(text: &[Self::Unit], replacement: u32, dst: &mut [u32]) -> usize {
        let mut units = 0usize;
        let mut count = 0usize;
        for slot in dst.iter_mut() {
            let Some((u, n)) = text.get(units..).and_then(|t| Self::next(t, replacement)) else {
                break;
            };
            *slot = u;
            units = units.wrapping_add(n);
            count = count.wrapping_add(1);
        }
        count
    }
}

/// UTF-8 (`hb_utf8_t`).
pub(crate) struct Utf8;
/// UTF-16 in native order (`hb_utf16_t`).
pub(crate) struct Utf16;
/// UTF-32, with surrogates and values past U+10FFFF replaced
/// (`hb_utf32_t`).
pub(crate) struct Utf32;
/// UTF-32 taken as it is (`hb_utf32_novalidate_t`).
pub(crate) struct Codepoints;
/// Latin-1 (`hb_latin1_t`).
pub(crate) struct Latin1;

#[inline(always)]
fn cont_u8(b: u8) -> Option<u32> {
    let t = u32::from(b).wrapping_sub(0x80);
    (t <= 0x3F).then_some(t)
}

#[inline(always)]
fn decode_utf8_step(text: &[u8], replacement: u32) -> Option<(u32, usize, &[u8])> {
    let &[b0, ref rest @ ..] = text else {
        return None;
    };
    if b0 <= 0x7F {
        return Some((u32::from(b0), 1, rest));
    }
    let c = u32::from(b0);
    let decoded = match b0 {
        0xC2..=0xDF => {
            if let &[b1, ref tail @ ..] = rest {
                cont_u8(b1).map(|t1| (((c & 0x1F) << 6) | t1, 2, tail))
            } else {
                None
            }
        }
        0xE0..=0xEF => {
            if let &[b1, b2, ref tail @ ..] = rest {
                match (cont_u8(b1), cont_u8(b2)) {
                    (Some(t1), Some(t2)) => {
                        let u = ((c & 0xF) << 12) | (t1 << 6) | t2;
                        (u >= 0x800 && !(0xD800..=0xDFFF).contains(&u)).then_some((u, 3, tail))
                    }
                    _ => None,
                }
            } else {
                None
            }
        }
        0xF0..=0xF4 => {
            if let &[b1, b2, b3, ref tail @ ..] = rest {
                match (cont_u8(b1), cont_u8(b2), cont_u8(b3)) {
                    (Some(t1), Some(t2), Some(t3)) => {
                        let u = ((c & 0x7) << 18) | (t1 << 12) | (t2 << 6) | t3;
                        (0x10000..=0x10FFFF).contains(&u).then_some((u, 4, tail))
                    }
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    };
    Some(decoded.unwrap_or((replacement, 1, rest)))
}

impl Utf for Utf8 {
    type Unit = u8;
    #[inline]
    fn add_chunk(
        text: &[u8],
        replacement: u32,
        cps: &mut [u32],
        clusters: &mut [u32],
        base_cluster: usize,
    ) -> (usize, usize) {
        let avail = cps.len().min(clusters.len());
        let (Some(dst_cp), Some(dst_cl)) = (cps.get_mut(..avail), clusters.get_mut(..avail)) else {
            return (0, 0);
        };
        let mut units = 0usize;
        let mut count = 0usize;
        if text.first().is_some_and(|&b| b < 0x80) {
            let ascii_n = text.len().min(avail);
            if let (Some(bytes), Some(acp), Some(acl)) = (
                text.get(..ascii_n),
                dst_cp.get_mut(..ascii_n),
                dst_cl.get_mut(..ascii_n),
            ) {
                for ((&b, cp), cl) in bytes.iter().zip(acp).zip(acl) {
                    if b >= 0x80 {
                        break;
                    }
                    *cp = u32::from(b);
                    *cl = u32::try_from(base_cluster.wrapping_add(units)).unwrap_or(u32::MAX);
                    units = units.wrapping_add(1);
                    count = count.wrapping_add(1);
                }
            }
            if count == avail || units == text.len() {
                return (units, count);
            }
        } else if text.first().is_some_and(|&b| (0xE0..=0xEF).contains(&b)) {
            let (chunks, _) = text.as_chunks::<3>();
            for ((&[b0, b1, b2], cp), cl) in
                chunks.iter().zip(dst_cp.iter_mut()).zip(dst_cl.iter_mut())
            {
                if !((0xE1..=0xEC).contains(&b0)
                    || (0xEE..=0xEF).contains(&b0)
                    || (b0 == 0xE0 && b1 >= 0xA0))
                    || ((b1 & 0xC0) ^ 0x80) | ((b2 & 0xC0) ^ 0x80) != 0
                {
                    break;
                }
                *cp = ((u32::from(b0) & 0x0F) << 12)
                    | ((u32::from(b1) & 0x3F) << 6)
                    | (u32::from(b2) & 0x3F);
                *cl = u32::try_from(base_cluster.wrapping_add(units)).unwrap_or(u32::MAX);
                units = units.wrapping_add(3);
                count = count.wrapping_add(1);
            }
            if count == avail || units == text.len() {
                return (units, count);
            }
        } else if text.first().is_some_and(|&b| (0xC2..=0xDF).contains(&b)) {
            let (chunks, _) = text.as_chunks::<2>();
            for ((&[b0, b1], cp), cl) in chunks.iter().zip(dst_cp.iter_mut()).zip(dst_cl.iter_mut())
            {
                if !(0xC2..=0xDF).contains(&b0) || (b1 & 0xC0) != 0x80 {
                    break;
                }
                *cp = ((u32::from(b0) & 0x1F) << 6) | (u32::from(b1) & 0x3F);
                *cl = u32::try_from(base_cluster.wrapping_add(units)).unwrap_or(u32::MAX);
                units = units.wrapping_add(2);
                count = count.wrapping_add(1);
            }
            if count == avail || units == text.len() {
                return (units, count);
            }
        }
        let mut rem = text.get(units..).unwrap_or(&[]);
        if let (Some(tail_cp), Some(tail_cl)) = (dst_cp.get_mut(count..), dst_cl.get_mut(count..)) {
            for (cp_slot, cl_slot) in tail_cp.iter_mut().zip(tail_cl.iter_mut()) {
                let Some((u, step, next_rem)) = decode_utf8_step(rem, replacement) else {
                    break;
                };
                *cp_slot = u;
                *cl_slot = u32::try_from(base_cluster.wrapping_add(units)).unwrap_or(u32::MAX);
                rem = next_rem;
                units = units.wrapping_add(step);
                count = count.wrapping_add(1);
            }
        }
        (units, count)
    }
    #[inline]
    fn add_context(text: &[u8], replacement: u32, dst: &mut [u32]) -> usize {
        let mut rem = text;
        let mut count = 0usize;
        for slot in dst.iter_mut() {
            let Some((u, _, next_rem)) = decode_utf8_step(rem, replacement) else {
                break;
            };
            *slot = u;
            rem = next_rem;
            count = count.wrapping_add(1);
        }
        count
    }
    #[inline]
    fn next(text: &[u8], replacement: u32) -> Option<(u32, usize)> {
        decode_utf8_step(text, replacement).map(|(u, step, _)| (u, step))
    }
    fn prev(text: &[u8], replacement: u32) -> Option<(u32, usize)> {
        let end = text.len();
        let mut start = end.checked_sub(1)?;
        while start > 0
            && text.get(start).is_some_and(|&b| b & 0xC0 == 0x80)
            && end.wrapping_sub(start) < 4
        {
            start = start.wrapping_sub(1);
        }
        let tail = text.get(start..).unwrap_or_default();
        match Utf8::next(tail, replacement) {
            Some((u, n)) if n == tail.len() => Some((u, n)),
            _ => Some((replacement, 1)),
        }
    }
}

impl Utf for Utf16 {
    type Unit = u16;
    fn next(text: &[u16], replacement: u32) -> Option<(u32, usize)> {
        let c = u32::from(*text.first()?);
        if !(0xD800..=0xDFFF).contains(&c) {
            return Some((c, 1));
        }
        if c <= 0xDBFF
            && let Some(&l) = text.get(1)
            && (0xDC00..=0xDFFF).contains(&l)
        {
            let u = ((c & 0x3FF) << 10 | (u32::from(l) & 0x3FF)).wrapping_add(0x10000);
            return Some((u, 2));
        }
        Some((replacement, 1))
    }
    fn prev(text: &[u16], replacement: u32) -> Option<(u32, usize)> {
        let (&last, rest) = text.split_last()?;
        let c = u32::from(last);
        if !(0xD800..=0xDFFF).contains(&c) {
            return Some((c, 1));
        }
        if c >= 0xDC00
            && let Some(&h) = rest.last()
            && (0xD800..=0xDBFF).contains(&h)
        {
            let u = ((u32::from(h) & 0x3FF) << 10 | (c & 0x3FF)).wrapping_add(0x10000);
            return Some((u, 2));
        }
        Some((replacement, 1))
    }
}

/// `hb_utf32_t`'s check.
fn valid_utf32(c: u32, replacement: u32) -> u32 {
    if c >= 0xD800 && (c <= 0xDFFF || c > 0x10FFFF) {
        replacement
    } else {
        c
    }
}

impl Utf for Utf32 {
    type Unit = u32;
    fn next(text: &[u32], replacement: u32) -> Option<(u32, usize)> {
        text.first().map(|&c| (valid_utf32(c, replacement), 1))
    }
    fn prev(text: &[u32], replacement: u32) -> Option<(u32, usize)> {
        text.last().map(|&c| (valid_utf32(c, replacement), 1))
    }
}

impl Utf for Codepoints {
    type Unit = u32;
    fn next(text: &[u32], _: u32) -> Option<(u32, usize)> {
        text.first().map(|&c| (c, 1))
    }
    fn prev(text: &[u32], _: u32) -> Option<(u32, usize)> {
        text.last().map(|&c| (c, 1))
    }
}

impl Utf for Latin1 {
    type Unit = u8;
    fn next(text: &[u8], _: u32) -> Option<(u32, usize)> {
        text.first().map(|&c| (u32::from(c), 1))
    }
    fn prev(text: &[u8], _: u32) -> Option<(u32, usize)> {
        text.last().map(|&c| (u32::from(c), 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn adr0452_i2_utf8_add_chunk_matches_next() {
        let samples: [&[u8]; 4] = [
            b"",
            b"hello world",
            "日本語テストabc".as_bytes(),
            &[
                b'a', 0xC3, 0xA9, 0x80, 0xE3, 0x81, 0x82, 0xED, 0xA0, 0x80, 0xF0, 0x9F, 0x98, 0x80,
                0xF4, 0x90, 0x80, 0x80, 0xE3, 0x81,
            ],
        ];
        for text in samples {
            for cap in [0usize, 1, 3, 8, 32] {
                let mut cps_chunk = alloc::vec![0u32; cap];
                let mut cls_chunk = alloc::vec![0u32; cap];
                let (consumed, written) =
                    Utf8::add_chunk(text, 0xFFFD, &mut cps_chunk, &mut cls_chunk, 7);

                let mut exp_cps = Vec::new();
                let mut exp_cls = Vec::new();
                let mut off = 0usize;
                while exp_cps.len() < cap {
                    let Some((u, n)) = text.get(off..).and_then(|t| Utf8::next(t, 0xFFFD)) else {
                        break;
                    };
                    exp_cps.push(u);
                    exp_cls.push(u32::try_from(7 + off).unwrap_or(u32::MAX));
                    off += n;
                }
                assert_eq!(consumed, off);
                assert_eq!(written, exp_cps.len());
                assert_eq!(cps_chunk.get(..written), Some(exp_cps.as_slice()));
                assert_eq!(cls_chunk.get(..written), Some(exp_cls.as_slice()));
            }
        }
    }

    #[test]
    fn adr0500_i1_utf8_two_byte_fast_path_matches_next() {
        let hebrew = "שלום עולם".as_bytes();
        let arabic = "مرحبا بالعالم".as_bytes();
        let mixed: &[u8] = &[
            0xD7, 0x90, b'a', 0xD7, 0x91, 0xE0, 0xA4, 0x95, 0xF0, 0x9F, 0x98, 0x80, 0xD7, 0x92,
        ];
        let samples: [&[u8]; 10] = [
            hebrew,
            arabic,
            mixed,
            &[0xC0, 0x80],
            &[0xC1, 0xBF],
            &[0xC2, 0x80, 0xC0, 0x80, 0xC1, 0x80, 0xDF, 0xBF],
            &[0xC2, 0x7F, 0xDF, 0xC0, 0xD7, 0x90],
            &[0xD0, 0x90, 0xD0, 0x41, 0xD0, 0x91],
            &[0xD7, 0x90, 0xD7],
            &[0xD7, 0x90, b'x'],
        ];
        for text in samples {
            for cap in [0usize, 1, 2, 3, 4, 8, 64] {
                let mut cps_chunk = alloc::vec![0u32; cap];
                let mut cls_chunk = alloc::vec![0u32; cap];
                let (consumed, written) =
                    Utf8::add_chunk(text, 0xFFFD, &mut cps_chunk, &mut cls_chunk, 13);

                let mut exp_cps = Vec::new();
                let mut exp_cls = Vec::new();
                let mut off = 0usize;
                while exp_cps.len() < cap {
                    let Some((u, n)) = text.get(off..).and_then(|t| Utf8::next(t, 0xFFFD)) else {
                        break;
                    };
                    exp_cps.push(u);
                    exp_cls.push(u32::try_from(13 + off).unwrap_or(u32::MAX));
                    off += n;
                }
                assert_eq!(consumed, off);
                assert_eq!(written, exp_cps.len());
                assert_eq!(cps_chunk.get(..written), Some(exp_cps.as_slice()));
                assert_eq!(cls_chunk.get(..written), Some(exp_cls.as_slice()));
            }
        }
    }
}
