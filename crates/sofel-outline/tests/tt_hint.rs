//! FreeType v35, FT_LOAD_TARGET_MONO, square sizes from 1 to 96 ppem.
#![allow(clippy::unwrap_used)]

use sofel_font::{Font, read::GlyphId};
use sofel_outline::{HintTarget, Outlines, Scratch};
use std::path::PathBuf;

#[test]
fn adr0064_i1_native_v35_load_targets_match_freetype() {
    // FT_LOAD_NO_AUTOHINT | FT_LOAD_NO_BITMAP with each FT_LOAD_TARGET_*.
    for target in [
        HintTarget::Normal,
        HintTarget::Light,
        HintTarget::Mono,
        HintTarget::Lcd,
        HintTarget::VerticalLcd,
    ] {
        let expected = if target == HintTarget::Mono {
            0x574c_9134_3a56_d1c3
        } else {
            0x93e7_1033_6c3d_97e1
        };
        check_target("Roboto-Regular.abc.ttf", 1..4, expected, target, false);
    }
}

#[test]
fn adr0064_i1_roboto_mono_points_match_freetype() {
    check_glyphs("Roboto-Regular.abc.ttf", 1..4, 0x574c_9134_3a56_d1c3);
}

#[test]
fn adr0064_i1_composite_mono_points_match_freetype() {
    check_glyphs("Roboto-Regular.abcAE.ttf", 7..8, 0x7ff2_198e_1634_dd43);
}

#[test]
fn adr0144_i1_i2_native_outlines_match_fresh_preparation() {
    use sofel_font::{
        read::Tag,
        var::{Location, Variation},
    };

    let Some(data) = fixture("harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf".into())
    else {
        return;
    };
    let font = Font::new(&data, 0).unwrap();
    let default = Location::default_ref();
    let varied = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 730.0,
        }],
    );
    let outlines = Outlines::new(font.default_instance());
    let load =
        |view: &Outlines<'_, '_, '_>, glyph, size, target, version, scratch: &mut Scratch| {
            if version == 35 {
                view.load_truetype_v35_with_advance(glyph, size, target, scratch)
            } else {
                view.load_truetype_v40(glyph, size, target, scratch)
            }
        };
    let mut scratch = Scratch::default();
    let mut control = Scratch::default();
    for location in [default, &varied] {
        let view = outlines.with_location(location);
        for glyph in [GlyphId(1), GlyphId(2), GlyphId(36)] {
            for (size, target, version) in [
                (16, HintTarget::Normal, 40),
                (17, HintTarget::Light, 40),
                (16, HintTarget::Normal, 40),
                (16, HintTarget::Mono, 35),
                (17, HintTarget::Light, 40),
                (16, HintTarget::Lcd, 40),
            ] {
                let fresh = Outlines::new(font.instance(location));
                let expected = load(&fresh, glyph, size, target, version, &mut control).unwrap();
                let actual = load(&view, glyph, size, target, version, &mut scratch).unwrap();
                assert_eq!(actual, expected);
                assert_eq!(scratch.points(), control.points());
                assert_eq!(scratch.point_tags(), control.point_tags());
                assert_eq!(scratch.contour_ends(), control.contour_ends());
            }
        }
    }
}

fn check_glyphs(name: &str, glyphs: core::ops::Range<u32>, expected: u64) {
    check_target(name, glyphs, expected, HintTarget::Mono, false);
}

fn check_target(
    name: &str,
    glyphs: core::ops::Range<u32>,
    expected: u64,
    target: HintTarget,
    v40: bool,
) {
    let relative_path = PathBuf::from("harfbuzz/test/api/fonts").join(name);
    check_sizes(relative_path, Some(glyphs), 1..=96, expected, target, v40);
}

fn check_sizes(
    relative_path: PathBuf,
    glyphs: Option<core::ops::Range<u32>>,
    sizes: core::ops::RangeInclusive<u16>,
    expected: u64,
    target: HintTarget,
    v40: bool,
) {
    let Some(data) = fixture(relative_path) else {
        return;
    };
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    // FNV-1a of the size, glyph ID, point count, then x/y/tag
    // for each point, horizontal advance, and count/end indices for the contours (little-endian i32).
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut add = |v: i32| {
        for byte in v.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
    };
    let glyphs = glyphs.unwrap_or(0..font.num_glyphs());
    for ppem in sizes {
        for glyph in glyphs.clone() {
            let (_, advance) = if v40 {
                outlines.load_truetype_v40(GlyphId(glyph), ppem, target, &mut scratch)
            } else {
                outlines.load_truetype_v35_with_advance(GlyphId(glyph), ppem, target, &mut scratch)
            }
            .unwrap();
            add(i32::from(ppem));
            add(i32::try_from(glyph).unwrap());
            add(i32::try_from(scratch.points().len()).unwrap());
            assert_eq!(scratch.point_tags().len(), scratch.points().len());
            for (point, &tag) in scratch.points().iter().zip(scratch.point_tags()) {
                add(point.x);
                add(point.y);
                add(i32::from(tag));
            }
            add(advance);
            add(i32::try_from(scratch.contour_ends().len()).unwrap());
            for &end in scratch.contour_ends() {
                add(i32::try_from(end).unwrap());
            }
        }
    }
    assert_eq!(hash, expected);
}

#[test]
fn adr0064_i1_native_v40_load_targets_match_freetype() {
    for target in [
        HintTarget::Normal,
        HintTarget::Light,
        HintTarget::Mono,
        HintTarget::Lcd,
        HintTarget::VerticalLcd,
    ] {
        let expected = if target == HintTarget::Mono {
            0x574c_9134_3a56_d1c3
        } else {
            0xeb5c_a042_4c4b_d436
        };
        let composite = match target {
            HintTarget::Mono => 0x7ff2_198e_1634_dd43,
            HintTarget::Normal | HintTarget::Light => 0x0181_6453_fe1d_548e,
            _ => 0x4db1_d897_a0d3_f126,
        };
        check_target("Roboto-Regular.abcAE.ttf", 7..8, composite, target, true);
        check_target("Roboto-Regular.abc.ttf", 1..4, expected, target, true);
    }
}

#[test]
fn adr0064_i1_full_roboto_at_16_ppem_matches_freetype_in_every_target() {
    for (target, v40_hash) in [
        (HintTarget::Normal, 0xda26_0ff5_f510_50ea),
        (HintTarget::Light, 0xda26_0ff5_f510_50ea),
        (HintTarget::Mono, 0x740a_d04b_e7d6_0ce1),
        (HintTarget::Lcd, 0x0abe_79a5_0b4c_59d9),
        (HintTarget::VerticalLcd, 0xda26_0ff5_f510_50ea),
    ] {
        for (v40, hash) in [(false, 0x740a_d04b_e7d6_0ce1), (true, v40_hash)] {
            check_sizes(
                "harfbuzz/perf/fonts/Roboto-Regular.ttf".into(),
                None,
                16..=16,
                hash,
                target,
                v40,
            );
        }
    }
}

fn fixture(relative_path: PathBuf) -> Option<Vec<u8>> {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"));
    let path = dir.join(relative_path);
    let Ok(data) = std::fs::read(&path) else {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "missing {}",
            path.display()
        );
        return None;
    };
    Some(data)
}

#[test]
fn adr0064_i1_v35_uses_hdmx_device_width() {
    let Some(mut data) = fixture("harfbuzz/test/api/fonts/Roboto-Regular.abc.ttf".into()) else {
        return;
    };
    let font = Font::new(&data, 0).unwrap();
    let table = font.table(sofel_font::read::Tag::new(b"hdmx")).unwrap();
    let offset = table.as_ptr() as usize - data.as_ptr() as usize;
    assert_eq!(table.get(8), Some(&9));
    *data.get_mut(offset + 9).unwrap() = 42; // Maximum width in the 9 ppem record.
    *data.get_mut(offset + 11).unwrap() = 42; // Width for glyph 1.
    let font = Font::new(&data, 0).unwrap();
    let outline = Outlines::new(font.default_instance());
    let (_, width) = outline
        .load_truetype_v35_with_advance(GlyphId(1), 9, HintTarget::Mono, &mut Scratch::default())
        .unwrap();
    assert_eq!(width, 42 * 64);
}

#[test]
fn adr0064_i1_tinos_italic_matches_freetype_in_every_target() {
    for target in [
        HintTarget::Normal,
        HintTarget::Light,
        HintTarget::Mono,
        HintTarget::Lcd,
        HintTarget::VerticalLcd,
    ] {
        for v40 in [false, true] {
            let expected = if v40 && target != HintTarget::Mono {
                0xc129_177b_c2bc_23e8
            } else {
                0x52ed_c78d_6c86_0f7e
            };
            check_sizes(
                "harfbuzz/test/subset/data/fonts/Tinos-Italic.ttf".into(),
                None,
                16..=16,
                expected,
                target,
                v40,
            );
        }
    }
}

#[test]
fn adr0064_i1_large_stix_glyph_uses_its_full_twilight_zone() {
    check_sizes(
        "harfbuzz/test/subset/data/fonts/STIXTwoMath-Regular.ttf".into(),
        Some(2257..2258),
        16..=16,
        0x32c3_c8b2_99a5_1497,
        HintTarget::Mono,
        false,
    );
}

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod tt_test_build;

#[test]
#[allow(clippy::indexing_slicing)]
fn adr0250_i1_i2_reused_tt_hint_work_isolates_glyph_state() {
    use tt_test_build::*;

    // Synthetic font exercising cross-glyph isolation across CVT, storage,
    // twilight zone, local FDEF shadowing, graphics state, operand stack, VM
    // errors, and composite programs (root ADR 0250 I1, I2).
    //
    // fpgm: FDEF 0 pushes 13.
    let fpgm = vec![0xb0, 0, 0x2c, 0xb0, 13, 0x2d];
    // prep: CVT[0] = 64, Storage[0] = 32, twilight[0] = (0, 64), zp = 1.
    let prep = vec![
        0xb1, 0, 64, 0x44, // WCVTP(0, 64)
        0xb1, 0, 32, 0x42, // WS(0, 32)
        0x00, // SVTCA[y]
        0xb0, 0, 0x16, // SZPS 0
        0xb1, 0, 64, 0x48, // SCFS(twilight 0, 64)
        0xb0, 1, 0x16, // SZPS 1
    ];
    let cvt = Buf::new().i16(200).done();

    let contaminate_ops: Vec<u8> = vec![
        0xb1, 0, 250, 0x44, // WCVTP(0, 250)
        0xb1, 0, 250, 0x42, // WS(0, 250)
        0x00, // SVTCA[y]
        0xb0, 0, 0x16, // SZPS 0 (leaks zp0/1/2 = 0)
        0xb1, 0, 220, 0x48, // SCFS(twilight 0, 220)
        0xb0, 1, 0x10, 0xb0, 2, 0x11, 0xb0, 3, 0x12, // rp0=1, rp1=2, rp2=3
        0xb0, 3, 0x17, // SLOOP 3
        0x7a, // ROFF
        0x4e, // FLIPOFF
        0xb0, 200, 0x1a, // SMD 200
        0xb0, 200, 0x1d, // SCVTCI 200
        0xb0, 200, 0x1e, // SSWCI 200
        0xb0, 200, 0x1f, // SSW 200
        0xb0, 1, 0x5e, // SDB 1
        0xb0, 1, 0x5f, // SDS 1
        0xb0, 1, 0x85, // SCANCTRL 1
        0xb0, 4, 0x8d, // SCANTYPE 4
        // Shadow FDEF 0 locally so calling 0 pushes 99 instead of 13.
        0xb0, 0, 0x2c, 0xb0, 99, 0x2d, // Push stale operands left on stack + move point 0.
        0xb0, 0, 0x2b, // CALL 0
        0xb1, 11, 22, // Extra stack residue
    ];
    let mut g1_code = contaminate_ops.clone();
    g1_code.extend([0xb0, 1, 0x16, 0xb1, 0, 128, 0x48]); // SZPS 1; SCFS(0, 128)

    // Victim glyph checks inherited defaults and tables (stack depth, storage,
    // CVT, FDEF 0, rounding, twilight pt 0) and moves points from those values.
    let victim_code: Vec<u8> = vec![
        0xb0, 0,    // pt = 0
        0x24, // DEPTH (1)
        0xb0, 0, 0x45, // RCVT(0)
        0xb0, 0, 0x43, // RS(0)
        0xb0, 0, 0x2b, // CALL 0
        0xb0, 96, 0x68, // ROUND[0](96)
        0x60, 0x60, 0x60, 0x60, // ADD * 4
        0x48, // SCFS(0, sum) using initial vectors + zp2=1
        0x00, // SVTCA[y]
        0xb0, 0, 0x15, // SZP2 0
        0xb0, 0, 0x46, // GC[0](twilight 0 current Y)
        0xb0, 1, 0x15, // SZP2 1
        0xb0, 1,    // pt = 1
        0x23, // SWAP => stack: [pt=1, twilight_y]
        0x48, // SCFS(1, twilight_y)
    ];

    // Glyph 3 contaminates state and fails with an invalid opcode.
    let mut g3_code = contaminate_ops;
    g3_code.push(0x8f);

    // Glyph 4 is a composite combining glyph 2 with composite instructions
    // that also inspect RCVT, RS, CALL 0, DEPTH, and SCFS.
    let mut g4_bytes = composite_glyph(
        &[Comp {
            glyph: 2,
            args: Args::Xy(10, 0),
            xf: Xf::None,
            flags: 0x0100, // WE_HAVE_INSTRUCTIONS
        }],
        [100, 0, 610, 700],
        false,
    );
    g4_bytes.extend_from_slice(&u16::try_from(victim_code.len()).unwrap().to_be_bytes());
    g4_bytes.extend_from_slice(&victim_code);

    let sq = |program: &[u8]| {
        simple_glyph(
            &[&[
                Pt::On(100, 0),
                Pt::On(100, 700),
                Pt::On(600, 700),
                Pt::On(600, 0),
            ]],
            false,
            program,
        )
    };
    let outlines_raw = vec![
        Vec::new(),
        sq(&g1_code),
        sq(&victim_code),
        sq(&g3_code),
        g4_bytes,
    ];
    let (glyf, loca) = glyf_loca(&outlines_raw, true);
    let maxp = Buf::new()
        .u32(0x0001_0000)
        .u16(5)
        .u16(4)
        .u16(1)
        .u16(8)
        .u16(2)
        .u16(2)
        .u16(4)
        .u16(4)
        .u16(2)
        .u16(2)
        .u16(64)
        .u16(0xffff)
        .u16(1)
        .u16(1)
        .done();
    let metrics = vec![(700, 100); 5];
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (
            b"head",
            head(HeadSpec {
                index_to_loc_format: 1,
                ..Default::default()
            }),
        ),
        (b"hhea", hhea(5)),
        (b"hmtx", hmtx(&metrics, &[])),
        (b"maxp", maxp),
        (b"cvt ", cvt),
        (b"fpgm", fpgm),
        (b"prep", prep),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    tables.sort_by_key(|(tag, _)| **tag);
    let sfnt_bytes = sfnt(&tables);
    let font = Font::new(&sfnt_bytes, 0).unwrap();

    for target in [HintTarget::Mono, HintTarget::Normal] {
        let outlines = Outlines::new(font.default_instance());
        let mut reused = Scratch::default();
        let mut fresh_outlines = Outlines::new(font.default_instance());
        let load = |o: &Outlines<'_, '_, '_>, g: u32, s: &mut Scratch| {
            if target == HintTarget::Mono {
                o.load_truetype_v35_with_advance(GlyphId(g), 16, target, s)
            } else {
                o.load_truetype_v40(GlyphId(g), 16, target, s)
            }
        };

        // Baseline fresh victim & composite outputs.
        let mut fresh2 = Scratch::default();
        let exp2 = load(&fresh_outlines, 2, &mut fresh2).unwrap();
        fresh_outlines = Outlines::new(font.default_instance());
        let mut fresh4 = Scratch::default();
        let exp4 = load(&fresh_outlines, 4, &mut fresh4).unwrap();

        // Contaminate successfully on glyph 1, then verify glyph 2 & 4 match fresh.
        load(&outlines, 1, &mut reused).unwrap();
        assert_eq!(load(&outlines, 2, &mut reused).unwrap(), exp2);
        assert_eq!(reused.points(), fresh2.points());
        assert_eq!(reused.point_tags(), fresh2.point_tags());
        assert_eq!(reused.contour_ends(), fresh2.contour_ends());

        // Contaminate and fail on glyph 3, then reuse without manual clear.
        assert!(load(&outlines, 3, &mut reused).is_err());
        assert_eq!(load(&outlines, 2, &mut reused).unwrap(), exp2);
        assert_eq!(reused.points(), fresh2.points());
        assert_eq!(reused.point_tags(), fresh2.point_tags());
        assert_eq!(reused.contour_ends(), fresh2.contour_ends());

        assert!(load(&outlines, 3, &mut reused).is_err());
        assert_eq!(load(&outlines, 4, &mut reused).unwrap(), exp4);
        assert_eq!(reused.points(), fresh4.points());
        assert_eq!(reused.point_tags(), fresh4.point_tags());
        assert_eq!(reused.contour_ends(), fresh4.contour_ends());
    }

    // Also verify real font glyphs across simple, composite, and error/empty glyphs.
    if let Some(data) = fixture("harfbuzz/perf/fonts/Roboto-Regular.ttf".into()) {
        let font = Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let mut reused = Scratch::default();
        for g in 0..font.num_glyphs().min(300) {
            let mut fresh = Scratch::default();
            let expected =
                outlines.load_truetype_v40(GlyphId(g), 16, HintTarget::Normal, &mut fresh);
            let actual =
                outlines.load_truetype_v40(GlyphId(g), 16, HintTarget::Normal, &mut reused);
            assert_eq!(actual, expected, "glyph {g}");
            if expected.is_ok() {
                assert_eq!(reused.points(), fresh.points(), "points {g}");
                assert_eq!(reused.point_tags(), fresh.point_tags(), "tags {g}");
                assert_eq!(reused.contour_ends(), fresh.contour_ends(), "ends {g}");
            }
        }
    }
}
