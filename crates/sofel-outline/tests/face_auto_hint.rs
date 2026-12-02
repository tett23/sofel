//! The automatic hinter through root ADR 0100's common face (sofel ADR
//! 0064, ADR 0086): errors and per-load properties. The results are
//! compared with FreeType in `sofel-conformance`'s `legacy_autohint`.
#![allow(clippy::unwrap_used)]

use sofel_font::FaceData;
use sofel_font::read::GlyphId;
use sofel_outline::{
    AutoHintCache, HintProperties, HintTarget, OutlineError, Scratch, load_face_auto_hinted,
};

/// One bare CFF glyph: a 100-unit square at (100, 100).
const BARE_CFF: &[u8] = &[
    1, 0, 4, 4, 0, 1, 1, 1, 2, b'A', 0, 1, 1, 1, 3, 160, 17, 0, 0, 0, 0, 0, 2, 1, 1, 2, 14, 14,
    248, 136, 239, 239, 21, 239, 139, 5, 139, 239, 5, 14,
];

/// The advance of a load and its points with tags.
type Slot = (Result<i32, OutlineError>, Vec<(i32, i32, u8)>);

fn slot(
    face: sofel_font::Face<'_>,
    cache: &mut AutoHintCache,
    properties: &HintProperties,
    target: HintTarget,
) -> Slot {
    let mut scratch = Scratch::default();
    let result =
        load_face_auto_hinted(face, GlyphId(1), 9, target, cache, properties, &mut scratch)
            .map(|(_, advance)| advance);
    let points = scratch
        .points()
        .iter()
        .zip(scratch.point_tags())
        .map(|(p, &tag)| (p.x, p.y, tag))
        .collect();
    (result, points)
}

#[test]
fn adr0064_i1_face_auto_hint_rejects_glyphs_out_of_range() {
    let data = FaceData::new(BARE_CFF).unwrap();
    let opened = data.open(0).unwrap();
    let face = opened.as_face();
    let mut cache = AutoHintCache::for_face(face, &HintProperties::default()).unwrap();
    let mut scratch = Scratch::default();
    assert_eq!(
        load_face_auto_hinted(
            face,
            GlyphId(face.glyph_count()),
            9,
            HintTarget::Normal,
            &mut cache,
            &HintProperties::default(),
            &mut scratch,
        ),
        Err(OutlineError::InvalidGlyphIndex)
    );
    assert!(scratch.points().is_empty());
}

#[test]
fn adr0086_i4_face_auto_hint_rejects_invalid_properties() {
    let data = FaceData::new(BARE_CFF).unwrap();
    let opened = data.open(0).unwrap();
    let face = opened.as_face();
    let mut invalid = HintProperties::default();
    invalid.autofitter.darkening_parameters = [0, 501, 0, 0, 0, 0, 0, 0];
    assert!(AutoHintCache::for_face(face, &invalid).is_err());
    let mut cache = AutoHintCache::for_face(face, &HintProperties::default()).unwrap();
    assert_eq!(
        slot(face, &mut cache, &invalid, HintTarget::Light).0,
        Err(OutlineError::InvalidHintProperties)
    );
    let script = HintProperties {
        fallback_script: Some(u32::MAX),
        ..HintProperties::default()
    };
    assert!(AutoHintCache::for_face(face, &script).is_err());
}

#[test]
fn adr0086_i3_face_auto_hint_properties_do_not_leak_between_loads() {
    let data = FaceData::new(BARE_CFF).unwrap();
    let opened = data.open(0).unwrap();
    let face = opened.as_face();
    let defaults = HintProperties::default();
    let mut darkening = HintProperties::default();
    darkening.autofitter.no_stem_darkening = false;
    let alone = |properties: &HintProperties| {
        let mut cache = AutoHintCache::for_face(face, &defaults).unwrap();
        slot(face, &mut cache, properties, HintTarget::Light)
    };
    let (plain, darkened) = (alone(&defaults), alone(&darkening));
    assert!(plain.0.is_ok());
    let mut cache = AutoHintCache::for_face(face, &defaults).unwrap();
    for _ in 0..2 {
        assert_eq!(
            slot(face, &mut cache, &darkening, HintTarget::Light),
            darkened
        );
        assert_eq!(slot(face, &mut cache, &defaults, HintTarget::Light), plain);
    }
}
