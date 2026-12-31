//! Sequential and indexed SID/CID lookups for the CFF charset writer (ADR 0119, ADR 0441).

use alloc::vec::Vec;

/// A contiguous range of glyphs `[first_glyph, end_glyph)` with consecutive
/// SIDs or CIDs starting at `first_sid`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CharsetRun {
    pub first_glyph: u32,
    pub end_glyph: u32,
    pub first_sid: u32,
}

/// Pre-parsed CFF format 1/2 charset runs for [`CffCache`](super::CffCache).
#[derive(Clone, Debug)]
pub(super) struct CharsetCache {
    pub runs: Vec<CharsetRun>,
    /// Pre-coalesced `(first_sid, first_glyph)` ranges for CID-keyed `retain-gids`.
    pub cid_ranges: Vec<(u32, u32)>,
    pub covered_end: u32,
}

impl CharsetCache {
    pub(super) fn new(data: &[u8], offset: i32, num_glyphs: u32, is_cid: bool) -> Option<Self> {
        let mut cursor = CharsetCursor::new(data, offset)?;
        let mut runs = Vec::new();
        let mut cid_ranges = Vec::new();
        let mut cur_glyph = 1u32;
        let mut last_cid = super::UNDEF_CODE.wrapping_sub(1);
        while cur_glyph < num_glyphs {
            let Some((range, remaining)) = cursor.records.split_at_checked(cursor.width) else {
                break;
            };
            let (first_sid, n_left) = match *range {
                [hi, lo, n] => (u16::from_be_bytes([hi, lo]), u16::from(n)),
                [hi, lo, a, b] => (u16::from_be_bytes([hi, lo]), u16::from_be_bytes([a, b])),
                _ => break,
            };
            cursor.records = remaining;
            let len = u32::from(n_left).saturating_add(1);
            let end_glyph = cur_glyph.saturating_add(len).min(num_glyphs);
            let sid = u32::from(first_sid);
            runs.push(CharsetRun {
                first_glyph: cur_glyph,
                end_glyph,
                first_sid: sid,
            });
            if is_cid {
                if sid != last_cid.wrapping_add(1) {
                    cid_ranges.push((sid, cur_glyph));
                }
                let step = end_glyph.saturating_sub(cur_glyph);
                last_cid = sid.wrapping_add(step.wrapping_sub(1));
            }
            cur_glyph = end_glyph;
        }
        Some(Self {
            runs,
            cid_ranges,
            covered_end: cur_glyph,
        })
    }

    pub(super) fn cursor(&self) -> CharsetRunsCursor<'_> {
        CharsetRunsCursor {
            runs: &self.runs,
            idx: 0,
        }
    }
}

/// Cursor over [`CharsetCache`] supporting linear advance and binary-search jumps.
pub(super) struct CharsetRunsCursor<'a> {
    runs: &'a [CharsetRun],
    idx: usize,
}

impl CharsetRunsCursor<'_> {
    pub(super) fn sid_and_left(&mut self, glyph: u32, num_glyphs: u32) -> Option<(u32, u32)> {
        if glyph == 0 || glyph >= num_glyphs {
            return Some((0, 1));
        }
        if let Some(cur) = self.runs.get(self.idx) {
            if glyph < cur.first_glyph {
                return None;
            }
            if glyph < cur.end_glyph {
                let sid = cur
                    .first_sid
                    .saturating_add(glyph.saturating_sub(cur.first_glyph));
                let left = cur.end_glyph.saturating_sub(glyph).max(1);
                return Some((sid, left));
            }
            let next_idx = self.idx.saturating_add(1);
            if let Some(next) = self.runs.get(next_idx)
                && glyph < next.end_glyph
            {
                self.idx = next_idx;
                let sid = next
                    .first_sid
                    .saturating_add(glyph.saturating_sub(next.first_glyph));
                let left = next.end_glyph.saturating_sub(glyph).max(1);
                return Some((sid, left));
            }
        }
        let rest = self.runs.get(self.idx..).unwrap_or(&[]);
        let step = rest.partition_point(|r| r.end_glyph <= glyph);
        self.idx = self.idx.saturating_add(step);
        let r = self.runs.get(self.idx)?;
        if glyph < r.first_glyph || glyph >= r.end_glyph {
            return None;
        }
        let sid = r
            .first_sid
            .saturating_add(glyph.saturating_sub(r.first_glyph));
        let left = r.end_glyph.saturating_sub(glyph).max(1);
        Some((sid, left))
    }
}

/// A cursor over the sanitized format 1 or 2 charset. The records slice
/// starts at the next unread range, and the current range starts at glyph 1
/// before the first record is read.
pub(super) struct CharsetCursor<'a> {
    records: &'a [u8],
    width: usize,
    first_glyph: u32,
    len: u32,
    first_sid: u32,
    #[cfg(test)]
    ranges_read: u32,
}

impl<'a> CharsetCursor<'a> {
    pub(super) fn new(data: &'a [u8], offset: i32) -> Option<Self> {
        if offset <= 2 {
            return None;
        }
        let (&format, records) = data.get(usize::try_from(offset).ok()?..)?.split_first()?;
        let width = match format {
            1 => 3,
            2 => 4,
            _ => return None,
        };
        Some(Self {
            records,
            width,
            first_glyph: 1,
            len: 0,
            first_sid: 0,
            #[cfg(test)]
            ranges_read: 0,
        })
    }

    /// The number of glyphs from `glyph` on whose SIDs follow the one that
    /// [`Self::sid`] just gave for it, at least 1.
    pub(super) fn left(&self, glyph: u32, num_glyphs: u32) -> u32 {
        self.first_glyph
            .saturating_add(self.len)
            .min(num_glyphs)
            .saturating_sub(glyph)
            .max(1)
    }

    /// Requests before the current range use the caller's random lookup.
    pub(super) fn sid(&mut self, glyph: u32, num_glyphs: u32) -> Option<u32> {
        if glyph == 0 || glyph >= num_glyphs {
            return Some(0);
        }
        if glyph < self.first_glyph {
            return None;
        }
        while glyph >= self.first_glyph.saturating_add(self.len) {
            let (range, remaining) = self.records.split_at_checked(self.width)?;
            let (first_sid, n_left) = match *range {
                [hi, lo, n] => (u16::from_be_bytes([hi, lo]), u16::from(n)),
                [hi, lo, a, b] => (u16::from_be_bytes([hi, lo]), u16::from_be_bytes([a, b])),
                _ => return None,
            };
            self.first_glyph = self.first_glyph.saturating_add(self.len);
            self.first_sid = u32::from(first_sid);
            self.len = u32::from(n_left).saturating_add(1);
            self.records = remaining;
            #[cfg(test)]
            {
                self.ranges_read = self.ranges_read.saturating_add(1);
            }
        }
        Some(
            self.first_sid
                .saturating_add(glyph.saturating_sub(self.first_glyph)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{CharsetCache, CharsetCursor};
    use sofel_font::read::cff::hb::HbCharset;

    #[test]
    fn adr0119_i1_i2_charset_ranges_are_read_once_in_glyph_order() -> Result<(), &'static str> {
        let format_1 = [0, 0, 0, 1, 255, 254, 2, 0, 11, 1];
        let format_2 = [0, 0, 0, 2, 255, 254, 0, 2, 0, 11, 0, 1];
        for (format, bytes) in [(1, format_1.as_slice()), (2, format_2.as_slice())] {
            let reference = HbCharset::Data {
                data: bytes,
                at: 3,
                format,
            };
            let mut cursor = CharsetCursor::new(bytes, 3).ok_or("range charset format")?;
            let num_glyphs = 6;
            for (glyph, reads) in [(0, 0), (1, 1), (2, 1), (3, 1), (4, 2), (5, 2), (6, 2)] {
                assert_eq!(
                    cursor.sid(glyph, num_glyphs),
                    Some(reference.sid(glyph, num_glyphs))
                );
                assert_eq!(cursor.ranges_read, reads);
            }
            assert_eq!(reference.sid(3, num_glyphs), 65536);
            assert_eq!(cursor.sid(2, num_glyphs), None);
            assert_eq!(
                cursor.sid(5, num_glyphs),
                Some(reference.sid(5, num_glyphs))
            );
            assert_eq!(cursor.ranges_read, 2);
        }
        let wide_range = [0, 0, 0, 2, 0, 5, 1, 0];
        let mut cursor = CharsetCursor::new(&wide_range, 3).ok_or("wide format 2 range")?;
        assert_eq!(cursor.sid(1, 258), Some(5));
        assert_eq!(cursor.sid(257, 258), Some(261));
        assert_eq!(cursor.ranges_read, 1);
        assert!(CharsetCursor::new(&[0, 0, 0, 2], 1).is_none());
        assert!(CharsetCursor::new(&[0, 0, 0, 0], 3).is_none());
        Ok(())
    }

    #[test]
    fn adr0441_i1_charset_cache_and_cid_retain_gids_parity() -> Result<(), &'static str> {
        let format_1 = [0, 0, 0, 1, 255, 254, 2, 0, 11, 1];
        let format_2 = [0, 0, 0, 2, 0, 10, 0, 2, 0, 13, 0, 1, 0, 30, 0, 2];
        for (bytes, num_glyphs) in [(format_1.as_slice(), 6u32), (format_2.as_slice(), 9u32)] {
            let cache = CharsetCache::new(bytes, 3, num_glyphs, true).ok_or("charset cache")?;
            assert_eq!(cache.covered_end, num_glyphs);
            let mut ref_cursor = CharsetCursor::new(bytes, 3).ok_or("ref cursor")?;
            let mut cached = cache.cursor();
            for g in [0, 1, 3, 4, 5, num_glyphs] {
                let expected = ref_cursor
                    .sid(g, num_glyphs)
                    .map(|sid| (sid, ref_cursor.left(g, num_glyphs)));
                assert_eq!(cached.sid_and_left(g, num_glyphs), expected);
            }
            // Out-of-order (backward) query returns None just like CharsetCursor.
            assert_eq!(cached.sid_and_left(2, num_glyphs), None);
        }
        // Contiguous SIDs across two format-2 runs coalesce in cid_ranges.
        let cc = CharsetCache::new(&format_2, 3, 9, true).ok_or("cid cache")?;
        assert_eq!(cc.cid_ranges, [(10, 1), (30, 6)]);
        // Truncated charset sets covered_end cleanly without crashing.
        let partial = [0, 0, 0, 2, 0, 5, 0, 1, 0, 99];
        let partial_cc = CharsetCache::new(&partial, 3, 10, true).ok_or("partial cache")?;
        assert_eq!(partial_cc.covered_end, 3);
        let mut pcur = partial_cc.cursor();
        assert_eq!(pcur.sid_and_left(2, 10), Some((6, 1)));
        assert_eq!(pcur.sid_and_left(5, 10), None);
        assert!(CharsetCache::new(&[0, 0, 0, 0], 3, 5, false).is_none());
        Ok(())
    }
}
