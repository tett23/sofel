//! Fixed-strike faces from BDF, PCF and Windows font resources.
use alloc::vec::Vec;

use crate::{
    Font, FontError, FtCharmap, FtCharmapSource,
    read::{GlyphId, ReadError},
};
use sofel_bitmapfont::{BdfFont, BdfProperty, Glyph, pcf::PcfFont, winfnt::WinFont};

/// A fixed bitmap format recognized by its file signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitmapFormat {
    /// Bitmap Distribution Format.
    Bdf,
    /// Portable Compiled Format.
    Pcf,
    /// A Windows FNT file or FON resource container.
    Windows,
}

impl BitmapFormat {
    /// Identifies a supported bitmap font signature.
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if BdfFont::is_bdf(bytes) {
            Some(Self::Bdf)
        } else if PcfFont::is_pcf(bytes) {
            Some(Self::Pcf)
        } else if WinFont::is_win_font(bytes) {
            Some(Self::Windows)
        } else {
            None
        }
    }
    /// Format name for diagnostics.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bdf => "BDF",
            Self::Pcf => "PCF",
            Self::Windows => "FNT/FON",
        }
    }
    /// Opens the selected face in this format.
    pub fn open(self, bytes: &[u8], index: u32) -> Result<BitmapFace, FontError> {
        let invalid = FontError::Read(ReadError::InvalidValue);
        match self {
            Self::Bdf | Self::Pcf if index != 0 => Err(FontError::IndexOutOfRange),
            Self::Bdf => BdfFont::parse(bytes)
                .map(BitmapFace::Bdf)
                .map_err(|_| invalid),
            Self::Pcf => PcfFont::parse(bytes)
                .map(BitmapFace::Pcf)
                .map_err(|_| invalid),
            Self::Windows => WinFont::parse(bytes, index)
                .map(BitmapFace::Windows)
                .map_err(|_| invalid),
        }
    }
}

impl Font<'_> {
    /// Opens a numbered BDF, PCF, FNT or FON bitmap face.
    pub fn from_bitmap(bytes: &[u8], index: u32) -> Result<BitmapFace, FontError> {
        BitmapFormat::detect(bytes)
            .ok_or(FontError::Read(ReadError::InvalidValue))?
            .open(bytes, index)
    }
}

/// Owned bitmap face with the format's native mapping and fixed strike.
#[derive(Clone, Debug)]
pub enum BitmapFace {
    /// BDF face, with one to eight coverage bits per pixel.
    Bdf(BdfFont),
    /// Monochrome PCF face.
    Pcf(PcfFont),
    /// Monochrome FNT face or selected Windows resource.
    Windows(WinFont),
}

impl BitmapFace {
    /// Number of faces in the input.
    pub fn face_count(&self) -> u32 {
        match self {
            Self::Windows(font) => font.num_faces(),
            _ => 1,
        }
    }
    /// Number of glyphs including the missing glyph.
    pub fn glyph_count(&self) -> usize {
        match self {
            Self::Bdf(f) => f.num_glyphs(),
            Self::Pcf(f) => f.num_glyphs(),
            Self::Windows(f) => f.num_glyphs(),
        }
    }
    /// Horizontal and vertical strike sizes in 26.6 pixels per em.
    pub fn ppem_26_6(&self) -> (u32, u32) {
        match self {
            Self::Bdf(f) => f.ppem_26_6(),
            Self::Pcf(f) => f.ppem_26_6(),
            Self::Windows(f) => f.ppem_26_6(),
        }
    }
    /// Number of packed coverage bits per pixel.
    pub fn bits_per_pixel(&self) -> u8 {
        match self {
            Self::Bdf(f) => f.bits_per_pixel(),
            _ => 1,
        }
    }
    /// Glyph for a character in the face's own encoding.
    pub fn nominal_glyph(&self, code: u32) -> Option<GlyphId> {
        match self {
            Self::Bdf(f) => f.nominal_glyph(code),
            Self::Pcf(f) => f.nominal_glyph(code),
            Self::Windows(f) => f.nominal_glyph(code),
        }
        .map(GlyphId)
    }
    /// Pixel metrics and packed bitmap for a glyph at its fixed strike.
    pub fn glyph(&self, id: GlyphId) -> Option<&Glyph> {
        match self {
            Self::Bdf(f) => f.glyph(id.0),
            Self::Pcf(f) => f.glyph(id.0),
            Self::Windows(f) => f.glyph(id.0),
        }
    }

    /// The BDF or PCF property `name` with FreeType's type and value
    /// (`FT_Get_BDF_Property`, root ADR 0193). A PCF face gives only
    /// atoms and integers. `None` for a name the face lacks and for a
    /// Windows face.
    pub fn bdf_property(&self, name: &[u8]) -> Option<BdfProperty<'_>> {
        match self {
            Self::Bdf(f) => f.property(name),
            Self::Pcf(f) => f.property(name),
            Self::Windows(_) => None,
        }
    }

    /// The charset encoding and registry, as FreeType's
    /// `FT_Get_BDF_Charset_ID` gives them (root ADR 0193). `None` where
    /// FreeType gives NULL: a pair that is missing or not both strings
    /// (for BDF, not both atoms with a value), and a Windows face. A PCF
    /// pair of empty strings is `Some((b"", b""))`.
    pub fn bdf_charset_id(&self) -> Option<(&[u8], &[u8])> {
        match self {
            Self::Bdf(f) => f.charset_id(),
            Self::Pcf(f) => f.charset_id(),
            Self::Windows(_) => None,
        }
    }

    /// FreeType's charmaps of a bitmap face. For a BDF or PCF face (root
    /// ADR 0193), one charmap, Unicode (platform 3, encoding 1) for a charset pair whose
    /// registry starts with `iso` in any case and goes on with `10646`,
    /// `8859` with encoding `1`, or `646.1991` with encoding `IRV`; with
    /// no encoding (0, 0) for any other pair; and without a pair, Adobe
    /// Standard (7, 0) for BDF and (0, 0) for PCF. For a Windows FNT face
    /// (root ADR 0197), one charmap as FreeType's Windows FNT driver makes
    /// it: (1, 0) for the header character set 77 (`FT_WinFNT_ID_MAC`)
    /// and (0, 0) for any other. The format is -1.
    pub fn ft_charmaps(&self) -> Vec<FtCharmap> {
        let charmap = |(platform_id, encoding_id)| FtCharmap {
            platform_id,
            encoding_id,
            format: -1,
            source: FtCharmapSource::Bitmap,
        };
        let ids = match (self, self.bdf_charset_id()) {
            (Self::Windows(f), _) if f.charset() == WINFNT_ID_MAC => (1, 0),
            (Self::Windows(_), _) => (0, 0),
            (_, Some((encoding, registry))) if is_unicode_charset(encoding, registry) => (3, 1),
            (Self::Bdf(_), None) => (7, 0),
            _ => (0, 0),
        };
        Vec::from([charmap(ids)])
    }
}

/// FreeType's `FT_WinFNT_ID_MAC`: the Windows FNT character set for which
/// the driver makes a Macintosh charmap.
const WINFNT_ID_MAC: u8 = 77;

/// Whether FreeType's BDF and PCF drivers make a Unicode charmap for a
/// charset pair.
fn is_unicode_charset(encoding: &[u8], registry: &[u8]) -> bool {
    let Some((iso, rest)) = registry.split_first_chunk::<3>() else {
        return false;
    };
    iso.eq_ignore_ascii_case(b"iso")
        && match rest {
            b"10646" => true,
            b"8859" => encoding == b"1",
            b"646.1991" => encoding == b"IRV",
            _ => false,
        }
}
