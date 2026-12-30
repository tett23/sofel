//! Sequential SID and CID lookups for the CFF charset writer (ADR 0119).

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
    use super::CharsetCursor;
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
}
