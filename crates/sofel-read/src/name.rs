//! The `name` (naming) table, formats 0 and 1 (ADR 0016).
//!
//! A record whose string lies outside the table reads as `None`; what to
//! do with it (FreeType skips the record, HarfBuzz drops the whole table)
//! is decided in `sofel-font`.
//!
//! Specification: <https://learn.microsoft.com/typography/opentype/spec/name>

use crate::be::{self, to_u32, to_usize};
use crate::{Diagnostic, Kind, ReadError, Tag};

/// The `name` tag.
pub const TAG: Tag = Tag::new(b"name");

const HEADER: usize = 6;
const RECORD: usize = 12;

/// One name record.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NameRecord {
    /// `platformID`.
    pub platform_id: u16,
    /// `encodingID`.
    pub encoding_id: u16,
    /// `languageID`. From 0x8000, an index into the language tag
    /// records (format 1) plus 0x8000.
    pub language_id: u16,
    /// `nameID`.
    pub name_id: u16,
    /// `length` of the string, in bytes.
    pub length: u16,
    /// `stringOffset`, from the start of the storage area.
    pub offset: u16,
}

/// Why a name or language-tag string could not be decoded (ADR 0134).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The encoding of this record is unsupported.
    UnsupportedEncoding,
    /// The bytes are not a well-formed string in the declared encoding.
    InvalidString,
    /// The record does not identify a readable range of string storage.
    UnreadableString,
}

#[derive(Clone, Copy)]
enum Encoding {
    Utf16Be,
    MacRoman,
}

/// One language tag record of format 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LangTagRecord {
    /// `length` of the tag string, in bytes.
    pub length: u16,
    /// `langTagOffset`, from the start of the storage area.
    pub offset: u16,
}

/// A view over the `name` table.
#[derive(Clone, Copy, Debug)]
pub struct Name<'a> {
    data: &'a [u8],
    format: u16,
    storage_offset: u16,
    records: &'a [[u8; RECORD]],
    lang_tags: &'a [[u8; 4]],
}

fn record_of(r: &[u8; RECORD]) -> NameRecord {
    let f = |i: usize| be::u16_at(r, i).unwrap_or(0);
    NameRecord {
        platform_id: f(0),
        encoding_id: f(2),
        language_id: f(4),
        name_id: f(6),
        length: f(8),
        offset: f(10),
    }
}

/// The bytes of a structure's header and arrays, for truncation reports.
fn needed(data: &[u8]) -> usize {
    let count = be::u16_at(data, 2).map_or(0, usize::from);
    let base = HEADER.saturating_add(count.saturating_mul(RECORD));
    if be::u16_at(data, 0) == Some(1) {
        let tags = be::u16_at(data, base).map_or(0, usize::from);
        base.saturating_add(2)
            .saturating_add(tags.saturating_mul(4))
    } else {
        base
    }
}

impl<'a> Name<'a> {
    /// A view over the header, the name records and, for format 1, the
    /// language tag records.
    ///
    /// Fails with [`ReadError::Truncated`] if they do not fit, and with
    /// [`ReadError::UnknownFormat`] if the format is neither 0 nor 1.
    pub fn new(data: &'a [u8]) -> Result<Name<'a>, ReadError> {
        let h = data
            .first_chunk::<HEADER>()
            .ok_or(ReadError::truncated(HEADER, data.len()))?;
        let format = u16::from_be_bytes([h[0], h[1]]);
        if format > 1 {
            return Err(ReadError::UnknownFormat(format));
        }
        let count = usize::from(u16::from_be_bytes([h[2], h[3]]));
        let storage_offset = u16::from_be_bytes([h[4], h[5]]);
        let truncated = ReadError::truncated(needed(data), data.len());
        let records = be::chunks_at::<RECORD>(data, HEADER, count).ok_or(truncated)?;
        let end = HEADER.saturating_add(count.saturating_mul(RECORD));
        let lang_tags = if format == 1 {
            let n = be::u16_at(data, end).ok_or(truncated)?;
            be::chunks_at::<4>(data, end.saturating_add(2), usize::from(n)).ok_or(truncated)?
        } else {
            &[]
        };
        Ok(Name {
            data,
            format,
            storage_offset,
            records,
            lang_tags,
        })
    }

    /// `format`: 0 or 1.
    pub fn format(&self) -> u16 {
        self.format
    }

    /// `count`: the number of name records.
    pub fn count(&self) -> u16 {
        u16::try_from(self.records.len()).unwrap_or(u16::MAX)
    }

    /// `storageOffset`: where the strings start, from the start of the table.
    pub fn storage_offset(&self) -> u16 {
        self.storage_offset
    }

    /// Name record `index`.
    pub fn record(&self, index: usize) -> Option<NameRecord> {
        self.records.get(index).map(record_of)
    }

    /// The name records in table order.
    pub fn records(&self) -> impl Iterator<Item = NameRecord> + 'a {
        self.records.iter().map(record_of)
    }

    /// The bytes of a record's string. `None` if they are not all in the table.
    pub fn string(&self, record: &NameRecord) -> Option<&'a [u8]> {
        self.storage(record.offset, record.length)
    }

    /// Strictly decodes one record from this table without allocating.
    ///
    /// Checks the entire string before returning its characters, including
    /// a valid storage range and paired UTF-16 surrogates.
    pub fn decode_record(
        &self,
        record: &NameRecord,
    ) -> Result<impl Iterator<Item = char> + use<'a>, DecodeError> {
        let data = self.strict_storage(record.offset, record.length)?;
        let encoding = match (record.platform_id, record.encoding_id) {
            (0, 0..=4) | (3, 0..=2 | 6 | 10) => Encoding::Utf16Be,
            (1, 0) => Encoding::MacRoman,
            _ => return Err(DecodeError::UnsupportedEncoding),
        };
        decode(data, encoding)
    }

    /// Strictly decodes a format 1 language tag at its zero-based index.
    pub fn decode_lang_tag(
        &self,
        index: usize,
    ) -> Result<impl Iterator<Item = char> + use<'a>, DecodeError> {
        let tag = self.lang_tag(index).ok_or(DecodeError::UnreadableString)?;
        decode(
            self.strict_storage(tag.offset, tag.length)?,
            Encoding::Utf16Be,
        )
    }

    fn strict_storage(&self, offset: u16, length: u16) -> Result<&'a [u8], DecodeError> {
        if usize::from(self.storage_offset) < needed(self.data) {
            return Err(DecodeError::UnreadableString);
        }
        self.storage(offset, length)
            .ok_or(DecodeError::UnreadableString)
    }

    /// `langTagCount`: the number of language tag records (0 in format 0).
    pub fn lang_tag_count(&self) -> u16 {
        u16::try_from(self.lang_tags.len()).unwrap_or(u16::MAX)
    }

    /// Language tag record `index` (format 1).
    pub fn lang_tag(&self, index: usize) -> Option<LangTagRecord> {
        self.lang_tags.get(index).map(|t| LangTagRecord {
            length: u16::from_be_bytes([t[0], t[1]]),
            offset: u16::from_be_bytes([t[2], t[3]]),
        })
    }

    /// The bytes of a language tag (UTF-16BE). `None` if they are not
    /// all in the table.
    pub fn lang_tag_string(&self, tag: &LangTagRecord) -> Option<&'a [u8]> {
        self.storage(tag.offset, tag.length)
    }

    fn storage(&self, offset: u16, length: u16) -> Option<&'a [u8]> {
        let start = usize::from(self.storage_offset).checked_add(usize::from(offset))?;
        be::slice_at(self.data, start, usize::from(length))
    }
}

fn decode(data: &[u8], encoding: Encoding) -> Result<impl Iterator<Item = char>, DecodeError> {
    let (utf16, roman) = match encoding {
        Encoding::Utf16Be => {
            let (units, trailing) = data.as_chunks::<2>();
            let decoded = char::decode_utf16(units.iter().copied().map(u16::from_be_bytes));
            if !trailing.is_empty() || decoded.clone().any(|unit| unit.is_err()) {
                return Err(DecodeError::InvalidString);
            }
            (Some(decoded), None)
        }
        Encoding::MacRoman => (None, Some(data)),
    };
    Ok(utf16
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .chain(roman.into_iter().flatten().copied().map(decode_mac_roman)))
}

fn decode_mac_roman(byte: u8) -> char {
    match byte {
        0..=127 => char::from(byte),
        _ => MAC_ROMAN
            .get(usize::from(byte & 0x7f))
            .copied()
            .unwrap_or_default(),
    }
}

// Macintosh Roman upper half, in byte order. ASCII occupies the lower half.
// <https://www.unicode.org/Public/MAPPINGS/VENDORS/APPLE/ROMAN.TXT>
const MAC_ROMAN: [char; 128] = [
    '\u{c4}', '\u{c5}', '\u{c7}', '\u{c9}', '\u{d1}', '\u{d6}', '\u{dc}', '\u{e1}', '\u{e0}',
    '\u{e2}', '\u{e4}', '\u{e3}', '\u{e5}', '\u{e7}', '\u{e9}', '\u{e8}', '\u{ea}', '\u{eb}',
    '\u{ed}', '\u{ec}', '\u{ee}', '\u{ef}', '\u{f1}', '\u{f3}', '\u{f2}', '\u{f4}', '\u{f6}',
    '\u{f5}', '\u{fa}', '\u{f9}', '\u{fb}', '\u{fc}', '\u{2020}', '\u{b0}', '\u{a2}', '\u{a3}',
    '\u{a7}', '\u{2022}', '\u{b6}', '\u{df}', '\u{ae}', '\u{a9}', '\u{2122}', '\u{b4}', '\u{a8}',
    '\u{2260}', '\u{c6}', '\u{d8}', '\u{221e}', '\u{b1}', '\u{2264}', '\u{2265}', '\u{a5}',
    '\u{b5}', '\u{2202}', '\u{2211}', '\u{220f}', '\u{3c0}', '\u{222b}', '\u{aa}', '\u{ba}',
    '\u{3a9}', '\u{e6}', '\u{f8}', '\u{bf}', '\u{a1}', '\u{ac}', '\u{221a}', '\u{192}', '\u{2248}',
    '\u{2206}', '\u{ab}', '\u{bb}', '\u{2026}', '\u{a0}', '\u{c0}', '\u{c3}', '\u{d5}', '\u{152}',
    '\u{153}', '\u{2013}', '\u{2014}', '\u{201c}', '\u{201d}', '\u{2018}', '\u{2019}', '\u{f7}',
    '\u{25ca}', '\u{ff}', '\u{178}', '\u{2044}', '\u{20ac}', '\u{2039}', '\u{203a}', '\u{fb01}',
    '\u{fb02}', '\u{2021}', '\u{b7}', '\u{201a}', '\u{201e}', '\u{2030}', '\u{c2}', '\u{ca}',
    '\u{c1}', '\u{cb}', '\u{c8}', '\u{cd}', '\u{ce}', '\u{cf}', '\u{cc}', '\u{d3}', '\u{d4}',
    '\u{f8ff}', '\u{d2}', '\u{da}', '\u{db}', '\u{d9}', '\u{131}', '\u{2c6}', '\u{2dc}', '\u{af}',
    '\u{2d8}', '\u{2d9}', '\u{2da}', '\u{b8}', '\u{2dd}', '\u{2db}', '\u{2c7}',
];

/// Checks a `name` table: an unknown format and truncated records (and
/// nothing else then), strings and language tags outside the table,
/// records not in the order of platform, encoding, language and name id,
/// and UTF-16BE strings (platforms 0 and 3) of odd length. Offsets are
/// those of the records.
pub fn validate(data: &[u8], report: &mut dyn FnMut(Diagnostic)) {
    let mut emit = |offset: usize, kind: Kind| report(Diagnostic::new(TAG, to_u32(offset), kind));
    let name = match Name::new(data) {
        Ok(n) => n,
        Err(ReadError::UnknownFormat(f)) => {
            return emit(
                0,
                Kind::UnknownFormat {
                    found: u32::from(f),
                },
            );
        }
        Err(_) => {
            return emit(
                0,
                Kind::Truncated {
                    needed: to_u32(needed(data)),
                    available: to_u32(data.len()),
                },
            );
        }
    };
    let out_of_bounds = |offset: u16, length: u16| Kind::OffsetOutOfBounds {
        offset: u32::from(name.storage_offset()).saturating_add(u32::from(offset)),
        length: u32::from(length),
        available: to_u32(data.len()),
    };
    let mut previous: Option<NameRecord> = None;
    for (i, r) in name.records().enumerate() {
        let at = HEADER.saturating_add(i.saturating_mul(RECORD));
        let key = |r: &NameRecord| (r.platform_id, r.encoding_id, r.language_id, r.name_id);
        if previous.is_some_and(|p| key(&r) < key(&p)) {
            emit(at, Kind::RecordsNotSorted { index: to_u32(i) });
        }
        previous = Some(r);
        if name.string(&r).is_none() {
            emit(at, out_of_bounds(r.offset, r.length));
        }
        if matches!(r.platform_id, 0 | 3) && r.length % 2 != 0 {
            emit(
                at,
                Kind::OddLength {
                    index: to_u32(i),
                    length: u32::from(r.length),
                },
            );
        }
    }
    let tags_at = HEADER
        .saturating_add(to_usize(u32::from(name.count())).saturating_mul(RECORD))
        .saturating_add(2);
    for i in 0..usize::from(name.lang_tag_count()) {
        if let Some(t) = name.lang_tag(i)
            && name.lang_tag_string(&t).is_none()
        {
            emit(
                tags_at.saturating_add(i.saturating_mul(4)),
                out_of_bounds(t.offset, t.length),
            );
        }
    }
}
