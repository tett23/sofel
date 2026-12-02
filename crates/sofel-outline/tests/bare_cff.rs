use sofel_font::Cff;
use sofel_font::read::GlyphId;
use sofel_geom::{Command, FnPen, Point};
use sofel_outline::{CBox, Scale, Scratch, draw_bare_cff};

const BARE_CFF: &[u8] = &[
    1, 0, 4, 4, // Header
    0, 1, 1, 1, 2, b'A', // Name INDEX
    0, 1, 1, 1, 3, 160, 17, // Top DICT INDEX
    0, 0, // String INDEX
    0, 0, // Global Subrs INDEX
    0, 1, 1, 1, 11, // CharStrings INDEX
    239, 239, 21, // 100 100 rmoveto
    239, 139, 5, // 100 0 rlineto
    139, 239, 5,  // 0 100 rlineto
    14, // endchar
];

#[test]
fn adr0065_i1_bare_cff_draws_unscaled_outline() {
    let face = Cff::from_bare(BARE_CFF, 0);
    assert!(face.is_ok());
    let Ok(face) = face else {
        return;
    };
    let mut scratch = Scratch::default();
    let mut commands = Vec::new();
    let result = draw_bare_cff(
        &face,
        GlyphId(0),
        Scale::Unscaled,
        &mut scratch,
        &mut FnPen(|command| commands.push(command)),
    );
    assert_eq!(
        result.map(|info| info.cbox),
        Ok(CBox {
            x_min: 100,
            y_min: 100,
            x_max: 200,
            y_max: 200
        })
    );
    assert_eq!(
        commands,
        vec![
            Command::MoveTo(Point { x: 100, y: 100 }),
            Command::LineTo(Point { x: 200, y: 100 }),
            Command::LineTo(Point { x: 200, y: 200 }),
            Command::LineTo(Point { x: 100, y: 100 }),
            Command::Close,
        ]
    );
}

/// The slot that the pinned FreeType's `ft-dump --native-hint 10 10
/// normal` prints for [`BARE_CFF`] saved as a file.
#[test]
fn adr0064_i1_bare_cff_hinted_triangle_matches_freetype_slot() {
    let face = sofel_font::BareCffFace::new(BARE_CFF, 0);
    assert!(face.is_ok());
    let Ok(face) = face else {
        return;
    };
    let mut scratch = Scratch::default();
    let loaded = sofel_outline::load_bare_cff_hinted(
        &face,
        GlyphId(0),
        10,
        &sofel_outline::HintProperties::default(),
        &mut scratch,
    );
    assert_eq!(loaded.map(|(_, advance)| advance), Ok(0));
    assert_eq!(
        scratch.points(),
        &[
            Point { x: 63, y: 63 },
            Point { x: 127, y: 63 },
            Point { x: 127, y: 127 },
        ]
    );
    assert_eq!(scratch.point_tags(), &[1, 1, 1]);
    assert_eq!(scratch.contour_ends(), &[2]);
}

#[test]
fn adr0086_i4_bare_cff_rejects_invalid_cff_properties() {
    let face = sofel_font::BareCffFace::new(BARE_CFF, 0);
    assert!(face.is_ok());
    let Ok(face) = face else {
        return;
    };
    let mut properties = sofel_outline::HintProperties::default();
    properties.cff.darkening_parameters[1] = 501;
    let mut scratch = Scratch::default();
    assert_eq!(
        sofel_outline::load_bare_cff_hinted(&face, GlyphId(0), 10, &properties, &mut scratch)
            .map(|(_, advance)| advance),
        Err(sofel_outline::OutlineError::InvalidHintProperties)
    );
}
