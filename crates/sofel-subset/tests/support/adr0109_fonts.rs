//! Fonts of sofel ADR 0109: valid inputs that reached `Unsupported`
//! before ADR 0109, and inputs with broken Device tables. They are built
//! with the test builders of `sofel-read` (`crate::build`) and shared by
//! `sofel-subset`'s tests and the HarfBuzz checks of `sofel-conformance`.

#![allow(dead_code)]

use crate::build::*;

/// The sample font of `sofel-read`'s builders with `extra` tables.
pub fn font_with(extra: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
    let mut t = sample_tables();
    t.extend(extra);
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

/// A font of four glyphs with only head, maxp and `extra`: no metrics
/// table limits the output to 65536 glyphs.
pub fn bare_font(extra: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
    let mut t: Vec<(&[u8; 4], Vec<u8>)> =
        vec![(b"head", head(HeadSpec::default())), (b"maxp", maxp05(4))];
    t.extend(extra);
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

/// A SingleSubst format 1 of `glyphs` by `delta`.
pub fn single(glyphs: &[u16], delta: u16) -> Vec<u8> {
    link(
        Buf::new().u16(1).u16(0).u16(delta).done(),
        vec![(2, 2, coverage1(glyphs))],
    )
}

/// A GSUB of `version` with one `liga` feature (lookup 0) and `lookups`.
fn gsub(version: u32, lookups: Vec<Vec<u8>>) -> Vec<u8> {
    gsubgpos(
        version,
        script_list(vec![(b"DFLT", script(lang_sys(0xffff, &[0]), vec![]))]),
        feature_list(&[(b"liga", &[0])]),
        lookup_list(lookups, false),
    )
}

/// GSUB 1.1 relabelled as `version` (1.2 or later) with the three 32-bit
/// list offsets of version 1.2 left zero, so that the 16-bit lists
/// apply: one `liga` feature of a SingleSubst of glyph 1 by 1.
pub fn gsub_minor(version: u32) -> Vec<u8> {
    let mut t = gsub(0x0001_0001, vec![lookup(1, 0, vec![single(&[1], 1)], None)]);
    t[0..4].copy_from_slice(&version.to_be_bytes());
    for at in [4, 6, 8] {
        let o = u16::from_be_bytes([t[at], t[at + 1]]) + 12;
        t[at..at + 2].copy_from_slice(&o.to_be_bytes());
    }
    t.splice(14..14, [0u8; 12]);
    t
}

/// A GDEF of `version` (1.4 or later: the 38-byte header) with a glyph
/// class definition of glyphs 1 to 5.
pub fn gdef_minor(version: u32) -> Vec<u8> {
    link(
        zeros(Buf::new().u32(version), 34).done(),
        vec![(4, 2, class_def2(&[(1, 5, 1)]))],
    )
}

/// GSUB 1.1 whose FeatureVariations of `fv_version` has one record with
/// `condition` that replaces `liga` (lookup 0) by lookup 1. From version
/// 1.1 on, the FeatureVariations has an empty LookupVariationRecord
/// array.
pub fn gsub_condition(fv_version: u32, condition: Vec<u8>) -> Vec<u8> {
    let mut t = gsub(
        0x0001_0001,
        vec![
            lookup(1, 0, vec![single(&[1], 1)], None),
            lookup(1, 0, vec![single(&[1], 2)], None),
        ],
    );
    let fv_at = u32::try_from(t.len()).unwrap();
    t[10..14].copy_from_slice(&fv_at.to_be_bytes());
    let conditions = link(Buf::new().u16(1).u32(0).done(), vec![(2, 4, condition)]);
    let replacement = Buf::new().u16(0).u16(1).u16(1).done();
    let substitutions = link(
        Buf::new().u32(0x10000).u16(1).u16(0).u32(0).done(),
        vec![(8, 4, replacement)],
    );
    let mut header = Buf::new().u32(fv_version).u32(1).u32(0).u32(0);
    if fv_version >= 0x0001_0001 {
        header = header.u32(0);
    }
    t.extend(link(
        header.done(),
        vec![(8, 4, conditions), (12, 4, substitutions)],
    ));
    t
}

/// A ConditionAxisRange (format 1) on axis 0.
pub fn axis_condition(min: i16, max: i16) -> Vec<u8> {
    Buf::new().u16(1).u16(0).i16(min).i16(max).done()
}

/// A ConditionValue (format 2) of `default` and row `index`.
pub fn value_condition(default: i16, index: u32) -> Vec<u8> {
    Buf::new().u16(2).i16(default).u32(index).done()
}

/// A ConditionAnd, ConditionOr or ConditionNegate (`format` 3, 4 or 5)
/// of `child`.
pub fn boolean_condition(format: u16, child: Vec<u8>) -> Vec<u8> {
    let mut c = format.to_be_bytes().to_vec();
    if format != 5 {
        c.push(1);
    }
    c.extend([0, 0, if format == 5 { 5 } else { 6 }]);
    c.extend(child);
    c
}

/// An item variation store of one region on axis 0 and one item data of
/// three rows (deltas 5, 7 and 9).
pub fn store3() -> Vec<u8> {
    link(
        Buf::new().u16(1).u32(0).u16(1).u32(0).done(),
        vec![
            (
                2,
                4,
                Buf::new()
                    .u16(1)
                    .u16(1)
                    .i16(0)
                    .i16(0x4000)
                    .i16(0x4000)
                    .done(),
            ),
            (
                8,
                4,
                Buf::new()
                    .u16(3)
                    .u16(1)
                    .u16(1)
                    .u16(0)
                    .i16(5)
                    .i16(7)
                    .i16(9)
                    .done(),
            ),
        ],
    )
}

/// GDEF 1.3 with a glyph class definition and `store3`.
pub fn gdef_store() -> Vec<u8> {
    link(
        zeros(Buf::new().u32(0x0001_0003), 14).done(),
        vec![(4, 2, class_def2(&[(1, 5, 1)])), (14, 4, store3())],
    )
}

/// An fvar with one `wght` axis (100, 400, 900) and no instances.
pub fn fvar_wght() -> Vec<u8> {
    let mut fvar = vec![0, 1, 0, 0];
    for value in [16u16, 2, 1, 20, 0, 10] {
        fvar.extend(value.to_be_bytes());
    }
    fvar.extend(*b"wght");
    for value in [100i32, 400, 900] {
        fvar.extend(value.checked_mul(65536).unwrap().to_be_bytes());
    }
    fvar.extend([0, 0, 1, 0]);
    fvar
}

/// A variable font whose GSUB FeatureVariations has one record with
/// `condition`, with GDEF's `store3` for ConditionValue.
pub fn condition_font(condition: Vec<u8>) -> Vec<u8> {
    font_with(vec![
        (b"GDEF", gdef_store()),
        (b"GSUB", gsub_condition(0x0001_0000, condition)),
        (b"fvar", fvar_wght()),
    ])
}

/// GSUB with a ContextSubst format 1 on glyph 1 followed by `second`
/// that applies a SingleSubst of glyph 1 by 1.
pub fn gsub_context1(second: u16) -> Vec<u8> {
    let rule = Buf::new().u16(2).u16(1).u16(second).u16(0).u16(1).done();
    let set = link(Buf::new().u16(1).u16(0).done(), vec![(2, 2, rule)]);
    let context = link(
        Buf::new().u16(1).u16(0).u16(1).u16(0).done(),
        vec![(2, 2, coverage1(&[1])), (6, 2, set)],
    );
    gsub(
        0x0001_0000,
        vec![
            lookup(5, 0, vec![context], None),
            lookup(1, 0, vec![single(&[1], 1)], None),
        ],
    )
}

/// A CPAL of one palette with four entries.
pub fn cpal_table() -> Vec<u8> {
    let records: Vec<[u8; 4]> = (0..4u8).map(|i| [i, i, i, 0xFF]).collect();
    cpal(4, &[0], &records, None)
}

/// A PaintSolid (format 2) of palette entry 1.
pub fn paint_solid() -> Vec<u8> {
    Buf::new().u8(2).u16(1).u16(0x4000).done()
}

/// A PaintVarSolid (format 3) of palette entry 1 and `var_index`.
pub fn paint_var_solid(var_index: u32) -> Vec<u8> {
    Buf::new().u8(3).u16(1).u16(0x4000).u32(var_index).done()
}

/// COLRv1 with `store3`: 'A' (glyph 1) is a PaintGlyph of glyph 2 ('B')
/// over `a_fill`; 'B' has its own base paint, `b_paint`, which only the
/// PaintGlyph retains when 'A' is kept.
pub fn colr_paint_glyph(a_fill: Vec<u8>, b_paint: Vec<u8>) -> Vec<u8> {
    let paints = vec![Buf::new().u8(10).u24(6).u16(2).done(), a_fill, b_paint];
    let mut colr = colr_v1(&[], &[], &paints, &[(1, 0), (2, 2)], &[], &[]);
    let offset = u32::try_from(colr.len()).unwrap();
    colr[30..34].copy_from_slice(&offset.to_be_bytes());
    colr.extend_from_slice(&store3());
    colr
}

/// `colr_paint_glyph` with CPAL in the sample font.
pub fn colr_font(a_fill: Vec<u8>, b_paint: Vec<u8>) -> Vec<u8> {
    font_with(vec![
        (b"COLR", colr_paint_glyph(a_fill, b_paint)),
        (b"CPAL", cpal_table()),
    ])
}

/// BASE 1.1 with `store3` and one horizontal BaseValues coordinate of
/// format 3 whose Device is `device`.
pub fn base_with_device(device: Vec<u8>) -> Vec<u8> {
    let axis = AxisSpec {
        tags: Some(vec![*b"romn"]),
        scripts: Some(vec![(
            *b"latn",
            Some(ScriptSpec {
                values: Some((0, vec![Some(Coord::F3(-120, Some(device)))])),
                ..ScriptSpec::default()
            }),
        )]),
    };
    base11(Some(&axis), None, Some(&store3()))
}

/// A CID-keyed CFF font of three glyphs: glyph 1 in Font DICT 0 and
/// glyph 2 in Font DICT 1 both call global subroutine 0, which calls
/// local subroutine 1 of the calling glyph's Font DICT. Glyph 2 also
/// calls its local subroutine 0 first when `fd1_local0`, so that Font
/// DICT 1 retains both locals and Font DICT 0 only local 1.
pub fn cff1_cid_shared_global(fd1_local0: bool) -> Vec<u8> {
    let local_0 = charstring(&[
        Cs::I(10),
        Cs::I(10),
        Cs::Op(21),
        Cs::I(10),
        Cs::I(-10),
        Cs::Op(5),
        Cs::Op(11),
    ]);
    let local_1 = charstring(&[
        Cs::I(0),
        Cs::I(10),
        Cs::Op(21),
        Cs::I(5),
        Cs::I(0),
        Cs::Op(5),
        Cs::Op(11),
    ]);
    let global = charstring(&[Cs::I(-106), Cs::Op(10), Cs::Op(11)]);
    let glyph_1 = charstring(&[Cs::I(-107), Cs::Op(29), Cs::Op(14)]);
    let glyph_2 = if fd1_local0 {
        charstring(&[Cs::I(-107), Cs::Op(10), Cs::I(-107), Cs::Op(29), Cs::Op(14)])
    } else {
        charstring(&[Cs::I(-107), Cs::Op(29), Cs::Op(14)])
    };
    let mut s = Cff1Spec::new(vec![charstring(&[Cs::Op(14)]), glyph_1, glyph_2]);
    s.private = None;
    s.gsubrs = vec![global];
    s.strings = vec![b"Adobe".to_vec(), b"Identity".to_vec()];
    s.charset = Some(vec![2, 0, 1, 0, 1]);
    s.cid = Some(CidSpec {
        ros: (391, 392, 0),
        fds: vec![
            (
                Vec::new(),
                dict(&[(&[0], 20)]),
                vec![vec![11], local_1.clone()],
            ),
            (Vec::new(), dict(&[(&[1], 20)]), vec![local_0, local_1]),
        ],
        fd_select: vec![3, 0, 2, 0, 0, 0, 0, 2, 1, 0, 3],
    });
    otto_font(3, vec![(b"CFF ", cff1(&s))])
}

/// A CFF2 font whose global subroutine 0 is a bare `callsubr`: the
/// caller pushes the local subroutine number. Glyph 1 passes local 0;
/// glyph 2 passes `second` (-107 for local 0, -106 for local 1).
pub fn cff2_caller_operand(second: i32) -> Vec<u8> {
    let local_0 = charstring(&[
        Cs::I(10),
        Cs::I(10),
        Cs::Op(21),
        Cs::I(10),
        Cs::I(-10),
        Cs::Op(5),
    ]);
    let local_1 = charstring(&[
        Cs::I(0),
        Cs::I(10),
        Cs::Op(21),
        Cs::I(5),
        Cs::I(0),
        Cs::Op(5),
    ]);
    let spec = Cff2Spec {
        gsubrs: vec![charstring(&[Cs::Op(10)])],
        charstrings: vec![
            vec![],
            charstring(&[Cs::I(-107), Cs::I(-107), Cs::Op(29)]),
            charstring(&[Cs::I(second), Cs::I(-107), Cs::Op(29)]),
        ],
        fds: vec![(vec![], vec![local_0, local_1])],
        ..Cff2Spec::default()
    };
    otto_font(3, vec![(b"CFF2", cff2(&spec))])
}
