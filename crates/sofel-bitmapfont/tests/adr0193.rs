//! Root ADR 0193 I1 and I2: BDF and PCF properties and charset pairs as
//! FreeType 2.15.0 gives them. The conformance test
//! `adr0193_face_properties` runs the same faces through `ft-dump`.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[path = "support/adr0193.rs"]
mod adr0193;

use adr0193::{PcfValue, bdf, pcf};
use sofel_bitmapfont::pcf::PcfFont;
use sofel_bitmapfont::{BdfFont, BdfProperty};

fn bdf_face(lines: &[&str]) -> BdfFont {
    BdfFont::parse(&bdf(lines)).unwrap()
}

#[test]
fn adr0193_i1_bdf_property_types_follow_freetype_table() {
    let face = bdf_face(&[
        "FONT_ASCENT 8",
        "RESOLUTION_X 75",
        "MY_NAME 12",
        "WEIGHT -5",
    ]);
    assert_eq!(face.property(b"FONT_ASCENT"), Some(BdfProperty::Integer(8)));
    assert_eq!(
        face.property(b"RESOLUTION_X"),
        Some(BdfProperty::Cardinal(75))
    );
    assert_eq!(
        face.property(b"MY_NAME"),
        Some(BdfProperty::Atom(Some(b"12")))
    );
    // A CARDINAL reads digits only; the minus sign stops it at zero.
    assert_eq!(face.property(b"WEIGHT"), Some(BdfProperty::Cardinal(0)));
    assert_eq!(
        face.property(b"DEFAULT_CHAR"),
        Some(BdfProperty::Cardinal(66))
    );
    assert_eq!(face.property(b"NOT_THERE"), None);
    assert_eq!(face.property(b""), None);
}

#[test]
fn adr0193_i1_bdf_atoms_lose_spaces_and_quotes() {
    let face = bdf_face(&[
        "FAMILY_NAME \"Test Face\"",
        "COPYRIGHT    \"  padded  \"   ",
        "FOUNDRY",
        "SLANT \"\"",
        "NOTICE plain words",
    ]);
    assert_eq!(
        face.property(b"FAMILY_NAME"),
        Some(BdfProperty::Atom(Some(b"Test Face")))
    );
    assert_eq!(
        face.property(b"COPYRIGHT"),
        Some(BdfProperty::Atom(Some(b"  padded  ")))
    );
    assert_eq!(face.property(b"FOUNDRY"), Some(BdfProperty::Atom(None)));
    assert_eq!(face.property(b"SLANT"), Some(BdfProperty::Atom(None)));
    assert_eq!(
        face.property(b"NOTICE"),
        Some(BdfProperty::Atom(Some(b"plain words")))
    );
}

#[test]
fn adr0193_i1_bdf_repeated_name_keeps_later_value() {
    let face = bdf_face(&[
        "FONT_ASCENT 7",
        "FAMILY_NAME \"One\"",
        "FONT_ASCENT 9",
        "FAMILY_NAME",
    ]);
    assert_eq!(face.property(b"FONT_ASCENT"), Some(BdfProperty::Integer(9)));
    assert_eq!(face.property(b"FAMILY_NAME"), Some(BdfProperty::Atom(None)));
}

#[test]
fn adr0193_i1_bdf_integers_are_cut_to_32_bits() {
    let face = bdf_face(&[
        "FONT_DESCENT 4294967297",
        "CAP_HEIGHT -2147483649",
        "RELATIVE_WEIGHT 4294967298",
        "X_HEIGHT 99999999999999999999999",
    ]);
    assert_eq!(
        face.property(b"FONT_DESCENT"),
        Some(BdfProperty::Integer(1))
    );
    assert_eq!(
        face.property(b"CAP_HEIGHT"),
        Some(BdfProperty::Integer(i32::MAX))
    );
    assert_eq!(
        face.property(b"RELATIVE_WEIGHT"),
        Some(BdfProperty::Cardinal(2))
    );
    // FreeType's `bdf_atol_` stops at `LONG_MAX`, whose low 32 bits are -1.
    assert_eq!(face.property(b"X_HEIGHT"), Some(BdfProperty::Integer(-1)));
}

#[test]
fn adr0193_i1_bdf_comments_and_glyph_ranges_are_not_properties() {
    let face = bdf_face(&[
        "COMMENT FONT_ASCENT 3",
        "_XFREE86_GLYPH_RANGES 0-127",
        "FONT_ASCENT 5",
    ]);
    assert_eq!(face.property(b"FONT_ASCENT"), Some(BdfProperty::Integer(5)));
    assert_eq!(face.property(b"COMMENT"), None);
    assert_eq!(face.property(b"_XFREE86_GLYPH_RANGES"), None);
}

#[test]
fn adr0193_i2_bdf_charset_pair_needs_both_atoms() {
    let both = bdf_face(&["CHARSET_REGISTRY \"ISO10646\"", "CHARSET_ENCODING \"1\""]);
    assert_eq!(both.charset_id(), Some((&b"1"[..], &b"ISO10646"[..])));
    let no_encoding = bdf_face(&["CHARSET_REGISTRY \"ISO8859\""]);
    assert_eq!(no_encoding.charset_id(), None);
    let empty = bdf_face(&["CHARSET_REGISTRY \"ISO8859\"", "CHARSET_ENCODING \"\""]);
    assert_eq!(empty.charset_id(), None);
}

#[test]
fn adr0193_i1_pcf_property_types_and_first_of_repeated_names() {
    let face = PcfFont::parse(&pcf(&[
        (b"RESOLUTION_X", PcfValue::Integer(75)),
        (b"FAMILY_NAME", PcfValue::Atom(b"Test")),
        (b"RESOLUTION_X", PcfValue::Integer(100)),
        (b"EMPTY", PcfValue::Atom(b"")),
    ]))
    .unwrap();
    assert_eq!(
        face.property(b"RESOLUTION_X"),
        Some(BdfProperty::Integer(75))
    );
    assert_eq!(
        face.property(b"FAMILY_NAME"),
        Some(BdfProperty::Atom(Some(b"Test")))
    );
    assert_eq!(face.property(b"EMPTY"), Some(BdfProperty::Atom(Some(b""))));
    assert_eq!(face.property(b"PIXEL_SIZE"), Some(BdfProperty::Integer(8)));
    assert_eq!(face.property(b"NOT_THERE"), None);
}

#[test]
fn adr0193_i1_pcf_keeps_only_the_first_256_properties() {
    let names: Vec<Vec<u8>> = (0..256).map(|i| format!("P{i:03}").into_bytes()).collect();
    let props: Vec<(&[u8], PcfValue<'_>)> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            (
                name.as_slice(),
                PcfValue::Integer(i32::try_from(i).unwrap()),
            )
        })
        .collect();
    // With PIXEL_SIZE first, the table has 257 properties.
    let face = PcfFont::parse(&pcf(&props)).unwrap();
    assert_eq!(face.property(b"P254"), Some(BdfProperty::Integer(254)));
    assert_eq!(face.property(b"P255"), None);
}

#[test]
fn adr0193_i2_pcf_charset_pair_needs_both_strings() {
    let both = PcfFont::parse(&pcf(&[
        (b"CHARSET_REGISTRY", PcfValue::Atom(b"ISO8859")),
        (b"CHARSET_ENCODING", PcfValue::Atom(b"2")),
    ]))
    .unwrap();
    assert_eq!(both.charset_id(), Some((&b"2"[..], &b"ISO8859"[..])));
    let empty = PcfFont::parse(&pcf(&[
        (b"CHARSET_REGISTRY", PcfValue::Atom(b"")),
        (b"CHARSET_ENCODING", PcfValue::Atom(b"")),
    ]))
    .unwrap();
    assert_eq!(empty.charset_id(), Some((&b""[..], &b""[..])));
    let no_encoding =
        PcfFont::parse(&pcf(&[(b"CHARSET_REGISTRY", PcfValue::Atom(b"ISO10646"))])).unwrap();
    assert_eq!(no_encoding.charset_id(), None);
    let integer = PcfFont::parse(&pcf(&[
        (b"CHARSET_REGISTRY", PcfValue::Atom(b"ISO10646")),
        (b"CHARSET_ENCODING", PcfValue::Integer(1)),
    ]))
    .unwrap();
    assert_eq!(integer.charset_id(), None);
}
