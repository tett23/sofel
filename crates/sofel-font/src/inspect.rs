//! Inspect license records and OpenType layout metadata without opening glyph
//! outlines or preparing shaping data (root ADR 0134).

use alloc::{string::String, vec::Vec};
use core::fmt;
use sofel_read::{
    ReadError, Tag, gpos, gsub,
    name::{self, DecodeError, Name},
    os2::{self, Os2},
    sfnt::{FontFile, Sfnt},
};

mod features;
pub use features::{
    Admission, Feature, FeatureRef, Language, LanguageInfo, LayoutInfo, ScriptInfo,
};

/// Errors opening the file or collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileError {
    /// The sfnt directory or collection header could not be read.
    Unreadable(ReadError),
    /// The input is not a supported sfnt, TTC/OTC or dfont container; a
    /// resource fork with a `POST` type record is unsupported (root
    /// ADR 0194).
    Unsupported,
    /// The collection or dfont contains no faces.
    EmptyCollection,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(error) => write!(f, "cannot read font file: {error}"),
            Self::Unsupported => f.write_str("expected a single sfnt, TTC/OTC collection or dfont"),
            Self::EmptyCollection => f.write_str("font collection has no faces"),
        }
    }
}

impl core::error::Error for FileError {}

/// Errors selecting or reading a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceError {
    /// The requested index is outside the file.
    IndexOutOfRange,
    /// The face index exists, but its directory could not be read.
    Unreadable(ReadError),
}

impl fmt::Display for FaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IndexOutOfRange => f.write_str("face index is out of range"),
            Self::Unreadable(error) => write!(f, "cannot read face directory: {error}"),
        }
    }
}

impl core::error::Error for FaceError {}

/// A borrowed single sfnt, TTC/OTC collection or dfont.
#[derive(Clone, Copy, Debug)]
pub struct FontInspection<'a> {
    file: FontFile<'a>,
}

impl<'a> FontInspection<'a> {
    /// Opens unwrapped sfnt, TTC/OTC or dfont bytes. Each collection or
    /// dfont face is opened on demand, so a malformed face does not hide
    /// later faces. dfont faces are numbered as `Font::new` numbers them
    /// (root ADR 0058); a resource fork with a `POST` type record is
    /// [`FileError::Unsupported`] (root ADR 0194).
    pub fn new(bytes: &'a [u8]) -> Result<Self, FileError> {
        let file = FontFile::new(bytes).map_err(FileError::Unreadable)?;
        match file {
            FontFile::Dfont(d) if d.has_post() => Err(FileError::Unsupported),
            FontFile::Dfont(d) if d.num_fonts() == 0 => Err(FileError::EmptyCollection),
            FontFile::Collection(c) if c.num_fonts() == 0 => Err(FileError::EmptyCollection),
            _ => Ok(Self { file }),
        }
    }

    /// The number of face slots in the container.
    pub fn face_count(&self) -> u32 {
        match self.file {
            FontFile::Sfnt(_) => 1,
            FontFile::Collection(collection) => collection.num_fonts(),
            FontFile::Dfont(dfont) => dfont.num_fonts(),
        }
    }

    /// Names, license records and layout features of one zero-based face.
    pub fn inspect_face(&self, index: u32) -> Result<FaceInfo, FaceError> {
        let sfnt = self.face(index)?;
        let names = read_names(&sfnt, true);
        Ok(FaceInfo {
            face_index: index,
            full_name: names.full_name,
            version: names.version,
            license: names.license,
            gsub: features::inspect(&sfnt, gsub::TAG),
            gpos: features::inspect(&sfnt, gpos::TAG),
        })
    }

    /// License records and the on-disk embedding flags of one zero-based
    /// face, without inspecting layout or decoding display names.
    pub fn inspect_license(&self, index: u32) -> Result<LicenseInfo, FaceError> {
        self.face(index)
            .map(|sfnt| read_names(&sfnt, false).license)
    }

    fn face(&self, index: u32) -> Result<Sfnt<'a>, FaceError> {
        if index >= self.face_count() {
            return Err(FaceError::IndexOutOfRange);
        }
        match self.file {
            FontFile::Sfnt(sfnt) => Ok(sfnt),
            FontFile::Collection(c) => c.font(index).map_err(FaceError::Unreadable),
            FontFile::Dfont(d) => d.font(index).map_err(FaceError::Unreadable),
        }
    }
}

/// The owned inspection result for one readable face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceInfo {
    /// Zero-based face number in the original file.
    pub face_index: u32,
    /// Records with name ID 4, the full font name.
    pub full_name: Vec<NameEntry>,
    /// Records with name ID 5, the font version.
    pub version: Vec<NameEntry>,
    /// License-related records from this face.
    pub license: LicenseInfo,
    /// Glyph substitution features.
    pub gsub: LayoutInfo,
    /// Glyph positioning features.
    pub gpos: LayoutInfo,
}

/// The license-related values stored in one face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LicenseInfo {
    /// Whether the record array of the name table could be read.
    pub name_table: NameTable,
    /// Records with name ID 0, copyright.
    pub copyright: Vec<NameEntry>,
    /// Records with name ID 13, license description.
    pub description: Vec<NameEntry>,
    /// Records with name ID 14, license information URL.
    pub url: Vec<NameEntry>,
    /// Raw `OS/2.fsType` bits or reason no bits could be read.
    pub fs_type: FsType,
}

/// State of a face's name table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameTable {
    /// No table record is present.
    Missing,
    /// The table or its record array could not be read.
    Unreadable,
    /// The record array could be read. Individual strings can still fail.
    Readable,
}

/// State of a face's `OS/2.fsType` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsType {
    /// No OS/2 table record is present.
    Missing,
    /// The table could not be read or its version was the missing sentinel.
    Unreadable,
    /// The original 16 bits, including when all are zero.
    Value(u16),
}

/// One selected name record, in original table order within its name ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameEntry {
    /// Zero-based index in the original name record array.
    pub record_index: usize,
    /// Original platform identifier.
    pub platform_id: u16,
    /// Original encoding identifier.
    pub encoding_id: u16,
    /// Original language identifier.
    pub language_id: u16,
    /// Strict decoding result for the record.
    pub text: NameText,
    /// Separate decoding result for a format 1 language-tag reference.
    pub language_tag: Option<NameText>,
}

/// The result of decoding one string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameText {
    /// The decoded string, including empty and whitespace-only strings.
    Decoded(String),
    /// The encoding is unsupported.
    UnsupportedEncoding,
    /// The bytes are malformed in their declared encoding.
    InvalidString,
    /// A valid range of string storage could not be read.
    UnreadableString,
}

impl NameText {
    fn from_decoded(result: Result<impl Iterator<Item = char>, DecodeError>) -> Self {
        match result {
            Ok(chars) => Self::Decoded(chars.collect()),
            Err(DecodeError::UnsupportedEncoding) => Self::UnsupportedEncoding,
            Err(DecodeError::InvalidString) => Self::InvalidString,
            Err(DecodeError::UnreadableString) => Self::UnreadableString,
        }
    }
}

/// Whether the directory identifies a readable byte range for a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableStatus {
    /// The directory does not contain the table.
    Missing,
    /// The directory entry is present but its byte range cannot be read.
    Unreadable,
    /// The declared byte range can be read, even if its content is damaged.
    Present,
}

enum TableBytes<'a> {
    Missing,
    Unreadable,
    Present(&'a [u8]),
}

fn table_bytes<'a>(sfnt: &Sfnt<'a>, tag: Tag) -> TableBytes<'a> {
    match sfnt.record(tag) {
        None => TableBytes::Missing,
        Some(record) => record
            .data(sfnt.file())
            .map_or(TableBytes::Unreadable, TableBytes::Present),
    }
}

fn read_fs_type(sfnt: &Sfnt<'_>) -> FsType {
    match table_bytes(sfnt, os2::TAG) {
        TableBytes::Missing => FsType::Missing,
        TableBytes::Unreadable => FsType::Unreadable,
        TableBytes::Present(data) => Os2::new(data)
            .ok()
            .filter(|table| table.version() != u16::MAX)
            .map_or(FsType::Unreadable, |table| FsType::Value(table.fs_type())),
    }
}

struct Names {
    full_name: Vec<NameEntry>,
    version: Vec<NameEntry>,
    license: LicenseInfo,
}

fn read_names(sfnt: &Sfnt<'_>, include_display_names: bool) -> Names {
    let (name_table, name) = match table_bytes(sfnt, name::TAG) {
        TableBytes::Missing => (NameTable::Missing, None),
        TableBytes::Unreadable => (NameTable::Unreadable, None),
        TableBytes::Present(data) => match Name::new(data) {
            Ok(name) => (NameTable::Readable, Some(name)),
            Err(_) => (NameTable::Unreadable, None),
        },
    };
    let mut result = Names {
        full_name: Vec::new(),
        version: Vec::new(),
        license: LicenseInfo {
            name_table,
            copyright: Vec::new(),
            description: Vec::new(),
            url: Vec::new(),
            fs_type: read_fs_type(sfnt),
        },
    };
    if let Some(name) = name {
        for (record_index, record) in name.records().enumerate() {
            let group = match record.name_id {
                0 => &mut result.license.copyright,
                4 if include_display_names => &mut result.full_name,
                5 if include_display_names => &mut result.version,
                13 => &mut result.license.description,
                14 => &mut result.license.url,
                _ => continue,
            };
            let language_tag = record
                .language_id
                .checked_sub(0x8000)
                .filter(|_| name.format() == 1)
                .map(|index| NameText::from_decoded(name.decode_lang_tag(usize::from(index))));
            group.push(NameEntry {
                record_index,
                platform_id: record.platform_id,
                encoding_id: record.encoding_id,
                language_id: record.language_id,
                text: NameText::from_decoded(name.decode_record(&record)),
                language_tag,
            });
        }
    }
    result
}
