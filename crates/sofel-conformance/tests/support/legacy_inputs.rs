//! Synthetic inputs for formats the real legacy corpus lacks (root ADR 0100 A1),
//! shared by the common face and legacy automatic hinter comparisons.

use sofel_conformance::paths;

use super::pfr_fixture;

pub const BARE_CFF: &[u8] = &[
    1, 0, 4, 4, 0, 1, 1, 1, 2, b'A', 0, 1, 1, 1, 3, 160, 17, 0, 0, 0, 0, 0, 2, 1, 1, 2, 14, 14,
    248, 136, 239, 239, 21, 239, 139, 5, 139, 239, 5, 14,
];

/// The synthetic inputs for formats the real corpus lacks (root ADR 0100 A1).
pub fn synthetic_outline_inputs() -> Vec<(&'static str, Vec<u8>)> {
    let mut cid = b"%!PS-Adobe-3.0 Resource-CIDFont\n\
/CIDFontName /TestCID def\n/CIDFontType 0 def\n\
/Registry (Adobe) def\n/Ordering (Identity) def\n/Supplement 0 def\n\
/CIDCount 1 def\n/FDBytes 1 def\n/GDBytes 2 def\n/CIDMapOffset 0 def\n\
/FDArray 1 array\n%ADOBeginFontDict\n\
dup 0 10 dict begin\n/FontName /TestCID def\n/FontType 1 def\n\
/FontMatrix [0.001 0 0 0.001 0 0] def\n\
/Private 1 dict begin /lenIV -1 def end\n\
end put\n%ADOEndFontDict\ndef\n(Binary) 24 StartData\n"
        .to_vec();
    cid.extend_from_slice(&[
        0, 0, 6, 0, 0, 24, 139, 248, 136, 13, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 39, 5, 9,
        14,
    ]);
    let mut cef =
        b"OTTO\x00\x02\x00\x20\x00\x01\x00\x00CFF \x00\x00\x00\x00\x00\x00\x00\x2c".to_vec();
    cef.extend_from_slice(&u32::try_from(BARE_CFF.len()).unwrap().to_be_bytes());
    cef.extend_from_slice(b"cmap\x00\x00\x00\x00\x00\x00\x00\x54\x00\x00\x00\x18");
    cef.extend_from_slice(BARE_CFF);
    cef.resize(84, 0);
    cef.extend_from_slice(&[
        0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12, 0, 6, 0, 12, 0, 0, 0, 65, 0, 1, 0, 1,
    ]);
    // A Type 42 wrapper around a real TrueType font, one CharStrings entry
    // per glyph, padded for FreeType's remaining-length check.
    let inner = std::fs::read(paths::testdata().join("extra-fonts/fonts/color-svg.ttf")).unwrap();
    let glyphs = sofel_font::Font::new(&inner, 0).unwrap().num_glyphs();
    let chars = (1..glyphs)
        .map(|id| format!("/G{id} {id} def\n"))
        .collect::<String>();
    let hex = inner
        .chunks(32_760)
        .map(|chunk| {
            format!(
                "<{}>\n",
                chunk.iter().map(|b| format!("{b:02x}")).collect::<String>()
            )
        })
        .collect::<String>();
    let mut type42 = format!(
        "%!PS-TrueTypeFont-1.0\n/FontName /TestOutline def\n/FontType 42 def\n/FontMatrix [1 0 0 1 0 0] def\n/FontBBox [0 0 1000 1000] def\n/PaintType 0 def\n/Encoding StandardEncoding def\n/CharStrings {glyphs} dict dup begin\n/.notdef 0 def\n{chars}end readonly def\n/sfnts [\n{hex}] def\n"
    )
    .into_bytes();
    type42.extend(std::iter::repeat_n(b' ', inner.len().saturating_mul(3)));
    vec![
        ("synthetic.cff", BARE_CFF.to_vec()),
        ("synthetic-cef.otf", cef),
        ("synthetic.cid", cid),
        ("synthetic.t42", type42),
        ("triangle.pfr", pfr_fixture::triangle()),
        ("kerning.pfr", pfr_fixture::with_kerning()),
        ("bitmap.pfr", pfr_fixture::bitmap_only()),
    ]
}
