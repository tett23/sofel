//! Root ADR 0404: subset serializer, repack, and table copy invariants (I1, I5).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_subset::{Input, Plan, Prepared, SetKind, subset};
use sofel_write::Serializer;

fn make_glyf_font(num_glyphs: usize, composites_from: usize) -> Vec<u8> {
    let simple = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(100, 0), Pt::On(100, 100)]],
        false,
        &[1, 2],
    );
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in 0..num_glyphs {
        loca.extend_from_slice(&((glyf.len() / 2) as u16).to_be_bytes());
        if g >= composites_from && g > 1 {
            let comp_g = composite_glyph(
                &[comp((g - 1) as u32, Args::Xy(10, 0))],
                [10, 0, 110, 100],
                false,
            );
            glyf.extend_from_slice(&comp_g);
        } else {
            glyf.extend_from_slice(&simple);
        }
        if glyf.len() % 2 == 1 {
            glyf.push(0);
        }
    }
    loca.extend_from_slice(&((glyf.len() / 2) as u16).to_be_bytes());

    let n = num_glyphs as u16;
    let long: Vec<(u16, i16)> = (0..n).map(|g| (500 + g, 0)).collect();
    let max_cp = 0x40u32 + (num_glyphs as u32 - 1);
    let cmap_table = cmap(&[
        (
            3,
            1,
            cmap4(&[
                seg(0x41, max_cp as u16, (1i32 - 0x41i32) as i16),
                seg(0xFFFF, 0xFFFF, 1),
            ]),
        ),
        (3, 10, cmap12_13(12, &[(0x41, max_cp, 1)])),
    ]);
    let mut tables = vec![
        (b"cmap", cmap_table),
        (b"glyf", glyf),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(n)),
        (b"hmtx", hmtx(&long, &[])),
        (b"loca", loca),
        (b"maxp", maxp05(n)),
    ];
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

fn make_cff_font() -> Vec<u8> {
    let cs0 = charstring(&[Cs::Op(14)]);
    let cs1 = charstring(&[Cs::I(100), Cs::I(100), Cs::Op(21), Cs::Op(14)]);
    let cs2 = charstring(&[Cs::I(200), Cs::I(0), Cs::Op(21), Cs::Op(14)]);
    let cff = cff1(&Cff1Spec::new(vec![cs0, cs1, cs2]));
    let long: Vec<(u16, i16)> = (0..3).map(|g| (500 + g, 0)).collect();
    let cmap_table = cmap(&[(
        3,
        1,
        cmap4(&[
            seg(0x41, 0x42, (1i32 - 0x41i32) as i16),
            seg(0xFFFF, 0xFFFF, 1),
        ]),
    )]);
    let mut tables = vec![
        (b"CFF ", cff),
        (b"cmap", cmap_table),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(3)),
        (b"hmtx", hmtx(&long, &[])),
        (b"maxp", maxp05(3)),
    ];
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

fn assert_plan_and_prepared_agree(font_bytes: &[u8], input: &Input) {
    let font = Font::new(font_bytes, 0).unwrap();
    let direct = subset(&font, input);
    let plan = Plan::new(&font, input);
    let prepared = Prepared::new(&font);
    let prep_plan = Plan::with_prepared(&font, &prepared, input);

    match (direct, plan, prep_plan) {
        (Ok(a), Ok(p), Ok(pp)) => {
            assert_eq!(p.new_to_old_glyphs(), pp.new_to_old_glyphs());
            assert_eq!(p.execute(&font).unwrap(), a);
            assert_eq!(pp.execute(&font).unwrap(), a);
        }
        (Err(e1), Err(e2), Err(e3)) => {
            assert_eq!(e1, e2);
            assert_eq!(e1, e3);
        }
        (Err(e1), Ok(p), Ok(pp)) => {
            let r1 = p.execute(&font).unwrap_err();
            let r2 = pp.execute(&font).unwrap_err();
            assert_eq!(e1, r1);
            assert_eq!(e1, r2);
        }
        (a, b, c) => panic!("mismatched results: {a:?}, {}, {}", b.is_ok(), c.is_ok()),
    }
}

#[test]
fn adr0404_i1_empty_one_char_and_one_glyph_consistent() {
    let glyf_font = make_glyf_font(28, 20);
    let cff_font = make_cff_font();

    let empty = Input::new();
    let one_char = Input::new().map_set(SetKind::Unicodes, |s| s.add(0x41));
    let one_glyph = Input::new().map_set(SetKind::Glyphs, |s| s.add(1));

    for font_bytes in [&glyf_font, &cff_font] {
        for input in [&empty, &one_char, &one_glyph] {
            assert_plan_and_prepared_agree(font_bytes, input);
        }
    }
}

#[test]
fn adr0404_i1_i5_glyph_closure_64_and_65_match() {
    // Glyphs 0..80, with composites from 60 onward referencing g - 1.
    let font_bytes = make_glyf_font(80, 60);
    let font = Font::new(&font_bytes, 0).unwrap();
    let prepared = Prepared::new(&font);

    let input_64 = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(1, 63));
    let input_65 = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(1, 64));

    for input in [&input_64, &input_65] {
        let p = Plan::new(&font, input).unwrap();
        let pp = Plan::with_prepared(&font, &prepared, input).unwrap();
        assert_eq!(p.new_to_old_glyphs(), pp.new_to_old_glyphs());
        assert_eq!(p.execute(&font).unwrap(), pp.execute(&font).unwrap());
        assert_eq!(subset(&font, input).unwrap(), p.execute(&font).unwrap());
    }
}

#[test]
fn adr0404_i1_offset_65535_and_65536_repack_boundary() {
    // Build a Serializer graph where root has two 16-bit offsets:
    // offset to leaf A is 4 (root size), leaf A has size `pad_len`,
    // so offset to leaf B is `4 + pad_len` (65535 vs 65536).
    let build_graph = |pad_len: usize| {
        let mut s = Serializer::new();
        let at_a = s.u16(0);
        let at_b = s.u16(0);
        s.push();
        s.extend(&[0xBB; 2]);
        let b = s.pop_pack(false);
        s.push();
        s.zeros(pad_len);
        let a = s.pop_pack(false);
        s.link16(at_a, a);
        s.link16(at_b, b);
        s.end().unwrap()
    };

    // Offset 65535 (= 4 + 65531): fits in 16-bit offset, repack keeps original order.
    let packed_65535 = build_graph(65531);
    let resolved = packed_65535.resolve().unwrap();
    let repacked_65535 = packed_65535.repack(Tag(*b"\0\0\0\0")).unwrap();
    assert_eq!(repacked_65535, resolved);
    assert_eq!(
        u16::from_be_bytes([repacked_65535[0], repacked_65535[1]]),
        4
    );
    assert_eq!(
        u16::from_be_bytes([repacked_65535[2], repacked_65535[3]]),
        65535
    );

    // Offset 65536 (= 4 + 65532): overflows 16-bit offset, repack reorders B before A.
    let packed_65536 = build_graph(65532);
    assert!(packed_65536.resolve().is_err());
    let repacked_65536 = packed_65536.repack(Tag(*b"\0\0\0\0")).unwrap();
    // Root (4 bytes) -> B (2 bytes, at offset 4) -> A (65532 bytes, at offset 6).
    assert_eq!(
        u16::from_be_bytes([repacked_65536[0], repacked_65536[1]]),
        6
    );
    assert_eq!(
        u16::from_be_bytes([repacked_65536[2], repacked_65536[3]]),
        4
    );
    assert_eq!(&repacked_65536[4..6], &[0xBB, 0xBB]);
}

#[test]
fn adr0404_i1_broken_coverage_and_truncated_cff() {
    // 1. GSUB SingleSubst with truncated/broken Coverage subtable.
    let broken_cov = vec![0x00, 0x01, 0x00, 0x05, 0x00, 0x01]; // format 1 claiming 5 glyphs, only 1 present
    let single = link(
        Buf::new().u16(2).u16(0).u16(1).u16(2).done(),
        vec![(2, 2, broken_cov)],
    );
    let langsys = Buf::new().u16(0).u16(0xFFFF).u16(1).u16(0).done();
    let script = link(Buf::new().u16(0).u16(0).done(), vec![(0, 2, langsys)]);
    let script_list = link(
        Buf::new().u16(1).tag(b"DFLT").u16(0).done(),
        vec![(6, 2, script)],
    );
    let feat = Buf::new().u16(0).u16(1).u16(0).done();
    let feature_list = link(
        Buf::new().u16(1).tag(b"liga").u16(0).done(),
        vec![(6, 2, feat)],
    );
    let lookup = link(
        Buf::new().u16(1).u16(0).u16(1).u16(0).done(),
        vec![(6, 2, single)],
    );
    let lookup_list = link(Buf::new().u16(1).u16(0).done(), vec![(2, 2, lookup)]);
    let gsub = link(
        Buf::new().u32(0x10000).u16(0).u16(0).u16(0).done(),
        vec![
            (4, 2, script_list),
            (6, 2, feature_list),
            (8, 2, lookup_list),
        ],
    );
    let mut tables = sample_tables();
    tables.push((b"GSUB", gsub));
    tables.sort_by_key(|(t, _)| **t);
    let broken_cov_font = sfnt(&tables);
    let input = Input::new().map_set(SetKind::Unicodes, |s| s.add(0x41));
    assert_plan_and_prepared_agree(&broken_cov_font, &input);

    // 2. Truncated CFF charstring (multi-byte integer prefix without operand bytes or endchar).
    let cs0 = charstring(&[Cs::Op(14)]);
    let cs1_trunc = vec![28, 0x01]; // truncated 3-byte integer
    let cff = cff1(&Cff1Spec::new(vec![cs0, cs1_trunc]));
    let long: Vec<(u16, i16)> = (0..2).map(|g| (500 + g, 0)).collect();
    let cmap_table = cmap(&[(
        3,
        1,
        cmap4(&[
            seg(0x41, 0x41, (1i32 - 0x41i32) as i16),
            seg(0xFFFF, 0xFFFF, 1),
        ]),
    )]);
    let mut cff_tables = vec![
        (b"CFF ", cff),
        (b"cmap", cmap_table),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(2)),
        (b"hmtx", hmtx(&long, &[])),
        (b"maxp", maxp05(2)),
    ];
    cff_tables.sort_by_key(|(t, _)| **t);
    let trunc_cff_font = sfnt(&cff_tables);
    assert_plan_and_prepared_agree(&trunc_cff_font, &input);
}
