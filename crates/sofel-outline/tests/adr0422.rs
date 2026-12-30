//! Root ADR 0422 invariants: keyed hashed 4-way native TrueType glyph slot
//! retention with evict-on-collision, first-load zero allocation, key
//! isolation across targets/ppem/version, scratch deformation isolation,
//! clone sharing, location boundary, and fallback behavior.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::{
    Font,
    read::{GlyphId, Tag},
    var::{Location, Variation},
};
use sofel_geom::Fixed;
use sofel_outline::{HintMode, HintTarget, OutlineError, OutlineInfo, Outlines, Scratch};

fn maxp_with_stack(glyphs: u16, max_stack: u16) -> Vec<u8> {
    Buf::new()
        .u32(0x0001_0000)
        .u16(glyphs)
        .u16(1024) // maxPoints
        .u16(8) // maxContours
        .u16(1024) // maxCompositePoints
        .u16(8) // maxCompositeContours
        .u16(2) // maxZones
        .u16(0) // maxTwilightPoints
        .u16(8) // maxStorage
        .u16(4) // maxFunctionDefs
        .u16(0) // maxInstructionDefs
        .u16(max_stack) // maxStackElements
        .u16(0xffff) // maxSizeOfInstructions
        .u16(4) // maxComponentElements
        .u16(2) // maxComponentDepth
        .done()
}

fn build_tt_font(
    outlines: Vec<Vec<u8>>,
    h_metrics: &[(u16, i16)],
    extra: Vec<(&[u8; 4], Vec<u8>)>,
) -> Vec<u8> {
    let glyphs = outlines.len() as u16;
    let (glyf, loca) = glyf_loca(&outlines, true);
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (
            b"head",
            head(HeadSpec {
                index_to_loc_format: 1,
                ..Default::default()
            }),
        ),
        (b"hhea", hhea(glyphs)),
        (b"hmtx", hmtx(h_metrics, &[])),
        (b"maxp", maxp_with_stack(glyphs, 64)),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    tables.extend(extra);
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

fn load_by_version(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    target: HintTarget,
    version: u8,
    scratch: &mut Scratch,
) -> Result<(OutlineInfo, i32), OutlineError> {
    if version == 35 {
        outlines.load_truetype_v35_with_advance(glyph, ppem, target, scratch)
    } else {
        outlines.load_truetype_v40(glyph, ppem, target, scratch)
    }
}

fn assert_matches_fresh(
    actual_outlines: &Outlines<'_, '_, '_>,
    fresh_outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    target: HintTarget,
    version: u8,
    actual_scratch: &mut Scratch,
) {
    let mut fresh_scratch = Scratch::default();
    let actual = load_by_version(
        actual_outlines,
        glyph,
        ppem,
        target,
        version,
        actual_scratch,
    );
    let expected = load_by_version(
        fresh_outlines,
        glyph,
        ppem,
        target,
        version,
        &mut fresh_scratch,
    );
    assert_eq!(
        actual, expected,
        "glyph={glyph:?} ppem={ppem} target={target:?} v={version}"
    );
    assert_eq!(actual_scratch.points(), fresh_scratch.points());
    assert_eq!(actual_scratch.point_tags(), fresh_scratch.point_tags());
    assert_eq!(actual_scratch.contour_ends(), fresh_scratch.contour_ends());
}

fn sample_variable_font() -> Vec<u8> {
    use Pt::On;
    // Glyph 1: simple with TrueType instructions shifting point 0 in x via SHPIX.
    let hinted = simple_glyph(
        &[&[On(100, 0), On(100, 700), On(600, 700), On(600, 0)]],
        false,
        // SVTCA[x], PUSHB[2] 0 64, SHPIX[1]
        &[0x01, 0xb1, 0, 64, 0x48],
    );
    // Glyph 2: simple without instructions.
    let unhinted = simple_glyph(&[&[On(50, 0), On(50, 500), On(450, 500)]], true, &[]);
    // Glyph 3: composite of 1 and 2.
    let composite = composite_glyph(
        &[comp(1, Args::Xy(0, 0)), comp(2, Args::Xy(200, 0))],
        [50, 0, 650, 700],
        false,
    );
    // Glyph 4: large simple glyph (> 4 KiB slot budget: 500 points * 9 bytes > 4096 bytes).
    let big_pts: Vec<Pt> = (0..500)
        .map(|i| {
            let v = (i % 100) as i16 * 5;
            if i % 2 == 0 {
                Pt::On(v, i as i16)
            } else {
                Pt::Off(v + 2, i as i16)
            }
        })
        .collect();
    let big = simple_glyph(&[&big_pts], false, &[0x00]);

    let mut glyphs = vec![Vec::new(); 1026];
    glyphs[1] = hinted;
    glyphs[2] = unhinted;
    glyphs[3] = composite;
    glyphs[4] = big;
    glyphs[1025] = simple_glyph(&[&[On(20, 10), On(20, 300), On(320, 300)]], false, &[0x00]);

    let metrics: Vec<(u16, i16)> = (0u16..1026)
        .map(|i| (500 + (i % 7) * 20, (i % 5).cast_signed() * 10))
        .collect();

    // fvar with wght axis [-1, 0, 1].
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [-65536i32, 0, 65536] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);

    let glyph_count: u16 = 1026;
    let header_len = 20usize;
    let offsets_len = (usize::from(glyph_count) + 1) * 4;
    let shared_tuples_offset = (header_len + offsets_len) as u32;
    let gvar_data_offset = shared_tuples_offset + 2;
    let mut g1_var = Buf::new()
        .u16(0x8001) // SHARED_POINT_NUMBERS | tupleCount(1)
        .u16(8) // offsetToSerializedData (4 + 4)
        .u16(11) // variationDataSize (1 + 1 + 8 + 1)
        .u16(0) // tupleIndex: shared tuple 0
        .u8(0) // shared point numbers = all points
        .u8(7) // 8 i8 x-deltas (4 outline + 4 phantom)
        .bytes(&[40, 40, 40, 40, 0, 0, 0, 0])
        .u8(0x86) // 7 zero y-deltas
        .u8(0x80) // 1 zero y-delta (total 11 bytes tuple data)
        .done();
    if !g1_var.len().is_multiple_of(2) {
        g1_var.push(0);
    }

    let mut gvar = Buf::new()
        .u16(1) // major
        .u16(0) // minor
        .u16(1) // axisCount
        .u16(1) // sharedTupleCount
        .u32(shared_tuples_offset)
        .u16(glyph_count)
        .u16(1) // flags = 32-bit offsets
        .u32(gvar_data_offset);
    let mut cur_off = 0u32;
    for gid in 0..=glyph_count {
        gvar = gvar.u32(cur_off);
        if gid == 1 {
            cur_off += g1_var.len() as u32;
        }
    }
    gvar = gvar.i16(0x4000); // shared tuple
    gvar = gvar.bytes(&g1_var);

    build_tt_font(
        glyphs,
        &metrics,
        vec![(b"fvar", fvar), (b"gvar", gvar.done())],
    )
}

#[test]
fn adr0422_i1_i3_i5_i6_key_isolation_clone_location_oblique_and_fallbacks() {
    let data = sample_variable_font();
    let font = Font::new(&data, 0).unwrap();
    let default_loc = Location::default_ref();
    let varied_loc = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 1.0,
        }],
    );

    let outlines = Outlines::new(font.instance(default_loc));
    let fresh_default = Outlines::new(font.instance(default_loc));
    let fresh_varied = Outlines::new(font.instance(&varied_loc));
    let mut scratch = Scratch::default();

    // 1. First load, second load (admission), third+ loads (hit) across simple/composite/empty/oversize.
    for _pass in 0..4 {
        for gid in [0, 1, 2, 3, 4, 1025] {
            assert_matches_fresh(
                &outlines,
                &fresh_default,
                GlyphId(gid),
                16,
                HintTarget::Normal,
                40,
                &mut scratch,
            );
        }
    }

    // 2. Oblique / slant deformation on Scratch does not corrupt retained slot.
    assert_matches_fresh(
        &outlines,
        &fresh_default,
        GlyphId(1),
        16,
        HintTarget::Normal,
        40,
        &mut scratch,
    );
    let expected_pts = scratch.points().to_vec();
    let sheared = scratch.oblique_slot();
    assert_ne!(scratch.points(), expected_pts.as_slice());
    assert_ne!(sheared, Default::default());
    let _ = scratch.slant_slot(Fixed(0x1000), Fixed(0x0800));
    assert_matches_fresh(
        &outlines,
        &fresh_default,
        GlyphId(1),
        16,
        HintTarget::Normal,
        40,
        &mut scratch,
    );
    assert_eq!(scratch.points(), expected_pts.as_slice());

    // 3. ppem, HintTarget (Normal/Light/Mono/Lcd/VerticalLcd), and VM version (v35/v40) never mis-hit.
    for version in [40u8, 35] {
        for target in [
            HintTarget::Normal,
            HintTarget::Light,
            HintTarget::Mono,
            HintTarget::Lcd,
            HintTarget::VerticalLcd,
        ] {
            for ppem in [16u16, 20, 16] {
                for gid in [0, 1, 2, 3, 4, 1025] {
                    assert_matches_fresh(
                        &outlines,
                        &fresh_default,
                        GlyphId(gid),
                        ppem,
                        target,
                        version,
                        &mut scratch,
                    );
                }
            }
        }
    }

    // 4. Outlines::clone shares published cache and matches fresh; with_location starts empty & isolated.
    let cloned = outlines.clone();
    for gid in [1, 2, 3, 1025] {
        assert_matches_fresh(
            &cloned,
            &fresh_default,
            GlyphId(gid),
            16,
            HintTarget::Normal,
            40,
            &mut scratch,
        );
    }

    let varied = outlines.with_location(&varied_loc);
    let mut varied_scratch = Scratch::default();
    let _ = fresh_default
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Normal, &mut scratch)
        .unwrap();
    let _ = varied
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Normal, &mut varied_scratch)
        .unwrap();
    assert_ne!(varied_scratch.points(), scratch.points());
    for _pass in 0..3 {
        for gid in [0, 1, 2, 3, 1025] {
            assert_matches_fresh(
                &varied,
                &fresh_varied,
                GlyphId(gid),
                16,
                HintTarget::Normal,
                40,
                &mut scratch,
            );
        }
    }

    // 5. Out-of-range glyph error never hits cache and returns InvalidGlyphIndex.
    for _ in 0..3 {
        assert_eq!(
            outlines.load_truetype_v40(GlyphId(9999), 16, HintTarget::Normal, &mut scratch),
            Err(OutlineError::InvalidGlyphIndex)
        );
    }
}

#[test]
fn adr0422_i1_i5_cff_and_varc_do_not_mis_hit() {
    let cs = charstring(&[
        Cs::I(500),
        Cs::I(0),
        Cs::I(100),
        Cs::Op(21), // rmoveto (width 500 + rmoveto)
        Cs::I(0),
        Cs::I(100),
        Cs::Op(5), // rlineto
        Cs::I(100),
        Cs::I(0),
        Cs::Op(5),
        Cs::Op(14), // endchar
    ]);
    let cff = cff1(&Cff1Spec::new(vec![cs.clone(), cs]));
    let otto = otto_font(2, vec![(b"CFF ", cff)]);
    let cff_font = Font::new(&otto, 0).unwrap();
    let cff_outlines = Outlines::new(cff_font.default_instance());
    let mut s1 = Scratch::default();
    let mut s2 = Scratch::default();
    for _ in 0..3 {
        assert_eq!(
            cff_outlines.load_with_hint(
                GlyphId(1),
                16,
                HintMode::NativeV40,
                HintTarget::Normal,
                &mut s1,
            ),
            Outlines::new(cff_font.default_instance()).load_with_hint(
                GlyphId(1),
                16,
                HintMode::NativeV40,
                HintTarget::Normal,
                &mut s2,
            )
        );
        assert_eq!(s1.points(), s2.points());
        assert_eq!(
            cff_outlines.load_truetype_v40(GlyphId(1), 16, HintTarget::Normal, &mut s1),
            Err(OutlineError::NoGlyphData)
        );
    }

    use Pt::On;
    let g1 = simple_glyph(&[&[On(10, 0), On(10, 200), On(210, 200)]], false, &[0x00]);
    let g2 = simple_glyph(&[&[On(30, 0), On(30, 300), On(330, 300)]], false, &[0x00]);
    let varc = Buf::new()
        .u32(0x0001_0000)
        .u32(24) // coverage offset
        .u32(0) // multiVarStore
        .u32(0) // conditionList
        .u32(0) // axisIndicesList
        .u32(30) // varCompositeGlyphs
        .bytes(&coverage1(&[1])) // 6 bytes at offset 24..30
        .u32(1) // CFF2 Index count = 1
        .u8(1) // offSize = 1
        .u8(1) // offset[0] = 1
        .u8(1) // offset[1] = 1 (empty record)
        .done();
    let varc_data = build_tt_font(
        vec![Vec::new(), g1, g2],
        &[(500, 0), (600, 10), (700, 30)],
        vec![(b"VARC", varc)],
    );
    let varc_font = Font::new(&varc_data, 0).unwrap();
    let varc_outlines = Outlines::new(varc_font.default_instance());
    let fresh_varc = Outlines::new(varc_font.default_instance());
    for _ in 0..3 {
        assert_matches_fresh(
            &varc_outlines,
            &fresh_varc,
            GlyphId(1),
            16,
            HintTarget::Normal,
            40,
            &mut s1,
        );
        assert_matches_fresh(
            &varc_outlines,
            &fresh_varc,
            GlyphId(2),
            16,
            HintTarget::Normal,
            40,
            &mut s1,
        );
    }
}
