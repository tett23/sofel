use core::fmt;

/// A 4-byte table or feature tag.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Tag(pub [u8; 4]);

impl PartialOrd for Tag {
    #[inline(always)]
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Tag {
    #[inline(always)]
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.to_u32().cmp(&other.to_u32())
    }
}

impl Tag {
    /// A tag from its four bytes.
    pub const fn new(bytes: &[u8; 4]) -> Tag {
        Tag(*bytes)
    }
    /// A tag from its big-endian `u32` value.
    pub const fn from_u32(v: u32) -> Tag {
        Tag(v.to_be_bytes())
    }
    /// The tag as a big-endian `u32` value.
    pub const fn to_u32(self) -> u32 {
        u32::from_be_bytes(self.0)
    }
}

/// Printable ASCII bytes as is, anything else as `?`.
impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|&b| {
            let c = if (0x20..0x7F).contains(&b) {
                char::from(b)
            } else {
                '?'
            };
            fmt::Write::write_char(f, c)
        })
    }
}

/// A glyph id. 32 bits wide so that 24-bit glyph ids (ISO OFF 5th
/// edition) need no other type.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct GlyphId(pub u32);

impl From<u16> for GlyphId {
    fn from(v: u16) -> GlyphId {
        GlyphId(u32::from(v))
    }
}

/// A 16.16 fixed-point number, as its raw value.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Fixed(pub i32);

/// A 2.14 fixed-point number, as its raw value.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct F2Dot14(pub i16);

/// Seconds since 1904-01-01 00:00 UTC.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct LongDateTime(pub i64);

/// The width of glyph and metric counts: 16 bits in `maxp`, `hhea` and
/// `hmtx`, 24 bits in `MAXP`, `HHEA` and `HMTX`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CountWidth {
    /// 16-bit counts (`maxp`, `hhea`, `hmtx`).
    U16,
    /// Wide-table selector: 24-bit glyph counts in `MAXP`, 32-bit metric
    /// counts in `HHEA` and `VHEA`.
    U24,
}

impl CountWidth {
    pub(crate) const fn bytes(self) -> usize {
        match self {
            CountWidth::U16 => 2,
            CountWidth::U24 => 3,
        }
    }
}

#[cfg(test)]
mod adr0495_tests {
    use super::Tag;

    #[test]
    fn adr0495_i3_tag_ord_matches_byte_lexicographical_order() {
        let samples: [[u8; 4]; 16] = [
            [0x00, 0x00, 0x00, 0x00],
            [0x00, 0x00, 0x00, 0x01],
            [0x20, 0x20, 0x20, 0x20],
            *b"CFF ",
            *b"CFF2",
            *b"OS/2",
            *b"head",
            [0x41, 0x7F, 0x00, 0x00],
            [0x41, 0x80, 0x00, 0x00],
            [0x41, 0x42, 0x7F, 0x00],
            [0x41, 0x42, 0x80, 0x00],
            [0x41, 0x42, 0x43, 0x7F],
            [0x41, 0x42, 0x43, 0x80],
            [0x7F, 0xFF, 0xFF, 0xFF],
            [0x80, 0x00, 0x00, 0x00],
            [0xFF, 0xFF, 0xFF, 0xFF],
        ];
        for &a in &samples {
            for &b in &samples {
                let ta = Tag(a);
                let tb = Tag(b);
                assert_eq!(ta.cmp(&tb), a.cmp(&b), "cmp mismatch for {a:?} vs {b:?}");
                assert_eq!(
                    ta.partial_cmp(&tb),
                    a.partial_cmp(&b),
                    "partial_cmp mismatch for {a:?} vs {b:?}"
                );
                assert_eq!(ta == tb, a == b, "eq mismatch for {a:?} vs {b:?}");
            }
        }
    }
}
