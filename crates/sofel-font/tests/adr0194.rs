//! Type 1 faces from `POST` resources and dfont inspection (root ADR 0194).
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "../../sofel-type1/tests/support/type1_triangle.rs"]
mod triangle;

use std::path::PathBuf;

use build::*;
use sofel_font::inspect::{FileError, FontInspection};
use sofel_font::read::GlyphId;
use sofel_font::read::sfnt::FontFile;
use sofel_font::{FaceData, FaceError, Font, FontError, OpenedFace};

fn sfnt_resource() -> (u16, Vec<u8>) {
    let body = sample_font();
    (1, Buf::new().u32(body.len() as u32).bytes(&body).done())
}

/// The triangle PFB split into `POST` resources, listed in reverse ID
/// order so that only sorting joins them correctly.
fn post_resources() -> Vec<(u16, Vec<u8>)> {
    let (_, pfb) = triangle::sample();
    let mut resources = pfb_to_post(&pfb, 7, 501);
    resources.reverse();
    resources
}

fn testdata() -> PathBuf {
    std::env::var_os("SOFEL_TESTDATA").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"),
        PathBuf::from,
    )
}

#[test]
fn adr0194_i1_post_and_sfnt_open_one_type1_face() {
    let (_, pfb) = triangle::sample();
    let direct = FaceData::new(&pfb).unwrap();
    let direct = direct.open(0).unwrap();
    for types in [
        vec![(b"POST", post_resources())],
        vec![
            (b"sfnt", vec![sfnt_resource()]),
            (b"POST", post_resources()),
        ],
    ] {
        let file = dfont_raw(&types);
        let data = FaceData::new(&file).unwrap();
        assert_eq!(data.face_count(), Ok(1));
        let opened = data.open(0).unwrap();
        assert!(matches!(opened, OpenedFace::Type1(_)));
        let face = opened.as_face();
        assert_eq!(face.font_format(), "Type 1");
        assert_eq!(face.glyph_count(), direct.as_face().glyph_count());
        for glyph in 0..face.glyph_count() {
            assert_eq!(
                face.h_advance(GlyphId(glyph), 20, None),
                direct.as_face().h_advance(GlyphId(glyph), 20, None)
            );
        }
        assert_eq!(
            face.nominal_glyph(u32::from(b'A')),
            direct.as_face().nominal_glyph(u32::from(b'A'))
        );
        assert!(matches!(data.open(1), Err(FaceError::IndexOutOfRange)));
    }
}

#[test]
fn adr0194_i1_post_reading_errors_reject_the_file() {
    let mut resources = post_resources();
    let last = resources.len() - 1;
    // The first resource in the data region (highest ID) now claims one
    // more byte than the data region holds.
    let mut over = resources[0].1.clone();
    let length = u32::from_be_bytes(over[..4].try_into().unwrap());
    over[..4].copy_from_slice(&(length + 1).to_be_bytes());
    let mut past_end = resources.clone();
    past_end.remove(0);
    past_end.push((resources[0].0, over));
    assert!(matches!(
        FaceData::new(&dfont_raw(&[(b"POST", past_end)])),
        Err(FaceError::Invalid)
    ));
    resources[last].1[..4].copy_from_slice(&0x0100_0000u32.to_be_bytes());
    assert!(FaceData::new(&dfont_raw(&[(b"POST", resources)])).is_err());
}

#[test]
fn adr0194_i5_post_files_have_no_sfnt_faces() {
    for types in [
        vec![(b"POST", post_resources())],
        vec![
            (b"sfnt", vec![sfnt_resource()]),
            (b"POST", post_resources()),
        ],
        vec![
            (b"POST", post_resources()),
            (b"sfnt", vec![sfnt_resource()]),
        ],
    ] {
        let file = dfont_raw(&types);
        for index in [0, 1, 2] {
            assert!(matches!(
                Font::new(&file, index),
                Err(FontError::IndexOutOfRange)
            ));
        }
        assert_eq!(
            FontInspection::new(&file).map(|_| ()),
            Err(FileError::Unsupported)
        );
    }
}

#[test]
fn adr0194_i3_sfnt_only_resource_forks_are_unchanged() {
    let file = dfont_raw(&[(b"sfnt", vec![sfnt_resource()])]);
    let data = FaceData::new(&file).unwrap();
    assert_eq!(data.face_count(), Ok(1));
    assert!(matches!(data.open(0).unwrap(), OpenedFace::Sfnt(_)));
    assert_eq!(Font::new(&file, 0).unwrap().num_glyphs(), 28);
}

#[test]
fn adr0194_i4_dfont_inspection_matches_each_standalone_sfnt() {
    let path = testdata().join("harfbuzz/test/shape/data/in-house/fonts/DFONT.dfont");
    let Ok(bytes) = std::fs::read(&path) else {
        panic!(
            "{} is missing (run scripts/fetch-testdata.sh)",
            path.display()
        );
    };
    let FontFile::Dfont(dfont) = FontFile::new(&bytes).unwrap() else {
        panic!("not a dfont");
    };
    let inspection = FontInspection::new(&bytes).unwrap();
    assert_eq!(inspection.face_count(), dfont.num_fonts());
    assert!(inspection.face_count() > 0);
    for index in 0..dfont.num_fonts() {
        let body = dfont.font(index).unwrap().file();
        let alone = FontInspection::new(body).unwrap();
        let mut expected = alone.inspect_face(0).unwrap();
        expected.face_index = index;
        assert_eq!(inspection.inspect_face(index), Ok(expected));
        assert_eq!(inspection.inspect_license(index), alone.inspect_license(0));
    }
    assert!(inspection.inspect_face(dfont.num_fonts()).is_err());
}
