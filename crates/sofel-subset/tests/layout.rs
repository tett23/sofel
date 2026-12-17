//! GSUB, GPOS and GDEF on hand-made fonts (ADR 0022, stage 3): the
//! layout closure, the feature filter and HarfBuzz's Coverage and
//! ClassDef format choices.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "support/fixture_input.rs"]
mod fixture_input;

use build::*;
use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::sfnt::Sfnt;
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};

/// Glyph id of a capital letter of the sample font ('A' is 1).
fn g(c: char) -> u16 {
    c as u16 - 0x40
}

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([d[at], d[at + 1]])
}

/// The bytes at the 16-bit offset stored at `at` of `d`.
fn follow(d: &[u8], at: usize) -> &[u8] {
    &d[u16_at(d, at) as usize..]
}

/// A GSUB or GPOS table with one script (`DFLT`, default language
/// system using every feature), `features` as `(tag, lookup indices)`
/// and `lookups` as `(type, subtable)` with one subtable each.
fn layout_table(features: &[(&[u8; 4], &[u16])], lookups: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut langsys = Buf::new().u16(0).u16(0xFFFF).u16(features.len() as u16);
    for i in 0..features.len() {
        langsys = langsys.u16(i as u16);
    }
    let script = link(
        Buf::new().u16(0).u16(0).done(),
        vec![(0, 2, langsys.done())],
    );
    let script_list = link(
        Buf::new().u16(1).tag(b"DFLT").u16(0).done(),
        vec![(6, 2, script)],
    );
    let mut fl = Buf::new().u16(features.len() as u16);
    for (tag, _) in features {
        fl = fl.tag(tag).u16(0);
    }
    let feature_list = link(
        fl.done(),
        features
            .iter()
            .enumerate()
            .map(|(i, (_, ls))| {
                let mut f = Buf::new().u16(0).u16(ls.len() as u16);
                for l in *ls {
                    f = f.u16(*l);
                }
                (2 + 6 * i + 4, 2, f.done())
            })
            .collect(),
    );
    let mut ll = Buf::new().u16(lookups.len() as u16);
    for _ in lookups {
        ll = ll.u16(0);
    }
    let lookup_list = link(
        ll.done(),
        lookups
            .iter()
            .enumerate()
            .map(|(i, (ty, st))| {
                let l = link(
                    Buf::new().u16(*ty).u16(0).u16(1).u16(0).done(),
                    vec![(6, 2, st.clone())],
                );
                (2 + 2 * i, 2, l)
            })
            .collect(),
    );
    link(
        Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done(),
        vec![
            (4, 2, script_list),
            (6, 2, feature_list),
            (8, 2, lookup_list),
        ],
    )
}

/// A LigatureSubst of `first` + `second` to `lig`.
fn ligature(first: u16, second: u16, lig: u16) -> Vec<u8> {
    let ligature = Buf::new().u16(lig).u16(2).u16(second).done();
    let set = link(Buf::new().u16(1).u16(0).done(), vec![(2, 2, ligature)]);
    link(
        Buf::new().u16(1).u16(0).u16(1).u16(0).done(),
        vec![(2, 2, coverage1(&[first])), (6, 2, set)],
    )
}

/// A SingleSubst format 1 of `glyphs` by `delta`.
fn single(glyphs: &[u16], delta: u16) -> Vec<u8> {
    link(
        Buf::new().u16(1).u16(0).u16(delta).done(),
        vec![(2, 2, coverage1(glyphs))],
    )
}

fn font_with(extra: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
    let mut t = sample_tables();
    t.extend(extra);
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

fn chars(s: &str) -> Input {
    Input::new().map_set(SetKind::Unicodes, |set| {
        s.chars().for_each(|c| set.add(c as u32));
    })
}

fn out_table(out: &[u8], tag: &[u8; 4]) -> Option<Vec<u8>> {
    Sfnt::new(out)
        .unwrap()
        .table(Tag::new(tag))
        .map(|t| t.to_vec())
}

fn num_glyphs(out: &[u8]) -> u16 {
    Font::new(out, 0).unwrap().num_glyphs() as u16
}

#[test]
fn ligature_closure() {
    let gsub = layout_table(&[(b"liga", &[0])], &[(4, ligature(g('A'), g('B'), g('Z')))]);
    let data = font_with(vec![(b"GSUB", gsub)]);
    let font = Font::new(&data, 0).unwrap();
    // A and B make Z.
    let out = subset(&font, &chars("AB")).unwrap();
    assert_eq!(num_glyphs(&out), 4);
    // A alone does not.
    let out = subset(&font, &chars("A")).unwrap();
    assert_eq!(num_glyphs(&out), 2);
    // Without the layout closure Z is not added, and the ligature, whose
    // result is gone, is dropped from the lookup.
    let input = chars("AB").with_flags(Flags::NO_LAYOUT_CLOSURE);
    let out = subset(&font, &input).unwrap();
    assert_eq!(num_glyphs(&out), 3);
    let gsub = out_table(&out, b"GSUB").unwrap();
    let lookup = follow(follow(&gsub, 8), 2);
    assert_eq!(u16_at(lookup, 4), 0, "no subtable is left");
}

#[test]
fn feature_filter() {
    // 'smcp' is not among the default features: its lookup and the
    // glyphs it would add are dropped.
    let gsub = layout_table(
        &[(b"liga", &[0]), (b"smcp", &[1])],
        &[
            (4, ligature(g('A'), g('B'), g('Z'))),
            (1, single(&[g('A')], g('Y') - g('A'))),
        ],
    );
    let data = font_with(vec![(b"GSUB", gsub)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("AB")).unwrap();
    assert_eq!(num_glyphs(&out), 4);
    let gsub = out_table(&out, b"GSUB").unwrap();
    assert_eq!(u16_at(follow(&gsub, 6), 0), 1, "one feature");
    assert_eq!(u16_at(follow(&gsub, 8), 0), 1, "one lookup");
    // Keeping every feature keeps both.
    let input = chars("AB").map_set(SetKind::LayoutFeatures, |s| {
        s.clear();
        s.invert();
    });
    let out = subset(&font, &input).unwrap();
    assert_eq!(num_glyphs(&out), 5);
    let gsub = out_table(&out, b"GSUB").unwrap();
    assert_eq!(u16_at(follow(&gsub, 8), 0), 2);
}

/// The coverage of the first subtable of the first lookup.
fn first_coverage(table: &[u8]) -> Vec<u8> {
    let lookup = follow(follow(table, 8), 2);
    let st = follow(lookup, 6);
    let cov = follow(st, 2);
    let len = match u16_at(cov, 0) {
        1 => 4 + 2 * u16_at(cov, 2) as usize,
        _ => 4 + 6 * u16_at(cov, 2) as usize,
    };
    cov[..len].to_vec()
}

#[test]
fn coverage_formats() {
    // A..E become F..J; five consecutive glyphs are one range, which is
    // smaller than five glyph ids (count > 3 * ranges): format 2.
    let gsub = layout_table(&[(b"liga", &[0])], &[(1, single(&[1, 2, 3, 4, 5], 5))]);
    let data = font_with(vec![(b"GSUB", gsub)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("ABCDE")).unwrap();
    let gsub = out_table(&out, b"GSUB").unwrap();
    assert_eq!(first_coverage(&gsub), vec![0, 2, 0, 1, 0, 1, 0, 5, 0, 0]);
    // A, C and E are renumbered 1, 2 and 3: one range of three glyphs,
    // and three ids are not more than three times one range: format 1.
    let out = subset(&font, &chars("ACE")).unwrap();
    let gsub = out_table(&out, b"GSUB").unwrap();
    assert_eq!(first_coverage(&gsub), vec![0, 1, 0, 3, 0, 1, 0, 2, 0, 3]);
    // The substitution keeps its constant delta (F is new glyph 4).
    let lookup = follow(follow(&gsub, 8), 2);
    let st = follow(lookup, 6);
    assert_eq!((u16_at(st, 0), u16_at(st, 4)), (1, 3));
}

fn gdef_with_classes(class_def: Vec<u8>) -> Vec<u8> {
    link(
        Buf::new()
            .u32(0x0001_0000)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .done(),
        vec![(4, 2, class_def)],
    )
}

fn gdef_with_unused_store(class_def: Vec<u8>) -> Vec<u8> {
    let store = Buf::new().u16(1).u32(8).u16(0).u16(0).u16(0).done();
    link(
        Buf::new()
            .u32(0x0001_0003)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u32(0)
            .done(),
        vec![(4, 2, class_def), (14, 4, store)],
    )
}

#[test]
fn unused_gdef_variation_store_is_removed() {
    let class_def = class_def2(&[(1, 5, 1)]);
    let data = font_with(vec![(b"GDEF", gdef_with_unused_store(class_def))]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("ABCDE")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    assert_eq!(
        u32::from_be_bytes(gdef[0..4].try_into().unwrap()),
        0x0001_0000
    );
    assert_eq!(glyph_class_def(&out), vec![0, 2, 0, 1, 0, 1, 0, 5, 0, 1]);
}

#[test]
fn adr0109_i1_gdef_caret_index_without_row_is_malformed() {
    let varidx = Buf::new().u16(0).u16(0).u16(0x8000).done();
    let caret = link(Buf::new().u16(3).i16(0).u16(0).done(), vec![(4, 2, varidx)]);
    let glyph = link(Buf::new().u16(1).u16(0).done(), vec![(2, 2, caret)]);
    let carets = link(
        Buf::new().u16(0).u16(1).u16(0).done(),
        vec![(0, 2, coverage1(&[1])), (4, 2, glyph)],
    );
    let store = Buf::new().u16(1).u32(8).u16(0).u16(0).u16(0).done();
    let gdef = link(
        Buf::new()
            .u32(0x0001_0003)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u32(0)
            .done(),
        vec![
            (4, 2, class_def2(&[(1, 5, 1)])),
            (8, 2, carets),
            (14, 4, store),
        ],
    );
    let data = font_with(vec![(b"GDEF", gdef)]);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        subset(&font, &chars("A")),
        Err(SubsetError::Malformed {
            tag: Tag::new(b"GDEF")
        })
    );
}

#[test]
fn gdef_store_with_gpos_without_variation_index_is_subset() {
    let gdef = gdef_with_unused_store(class_def2(&[(1, 5, 1)]));
    let gpos = layout_table(&[], &[]);
    let data = font_with(vec![(b"GDEF", gdef), (b"GPOS", gpos)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("A")).unwrap();
    assert!(out_table(&out, b"GDEF").is_some());
    let copied_gpos = chars("A").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"GPOS").to_u32());
    });
    let out = subset(&font, &copied_gpos).unwrap();
    assert_eq!(out_table(&out, b"GPOS"), Some(layout_table(&[], &[])));
}

#[test]
fn gdef_store_with_math_without_variation_index_is_subset() {
    let gdef = gdef_with_unused_store(class_def2(&[(1, 5, 1)]));
    let math = Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done();
    let data = font_with(vec![(b"GDEF", gdef), (b"MATH", math)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("A")).unwrap();
    assert!(out_table(&out, b"GDEF").is_some());
}

#[test]
fn adr0109_i1_gpos_index_without_gdef_row_is_malformed() {
    let gdef = gdef_with_unused_store(class_def2(&[(1, 5, 1)]));
    let varidx = Buf::new().u16(0).u16(0).u16(0x8000).done();
    let single = link(
        Buf::new().u16(1).u16(0).u16(0x0040).u16(0).done(),
        vec![(2, 2, coverage1(&[1])), (6, 2, varidx)],
    );
    let gpos = layout_table(&[(b"kern", &[0])], &[(1, single)]);
    let data = font_with(vec![(b"GDEF", gdef), (b"GPOS", gpos)]);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        subset(&font, &chars("A")),
        Err(SubsetError::Malformed {
            tag: Tag::new(b"GPOS")
        })
    );
    let copied_gpos_without_gdef = chars("A")
        .map_set(SetKind::NoSubsetTables, |set| {
            set.add(Tag::new(b"GPOS").to_u32())
        })
        .map_set(SetKind::DropTables, |set| {
            set.add(Tag::new(b"GDEF").to_u32())
        });
    let out = subset(&font, &copied_gpos_without_gdef).unwrap();
    assert!(out_table(&out, b"GDEF").is_none());
    assert_eq!(out_table(&out, b"GPOS"), out_table(&data, b"GPOS"));
}

fn singlepos_with_variation_index(format: u16) -> Vec<u8> {
    let device = |inner| Buf::new().u16(0).u16(inner).u16(0x8000).done();
    let single = if format == 1 {
        link(
            Buf::new().u16(1).u16(0).u16(0x0040).u16(0).done(),
            vec![(2, 2, coverage1(&[g('B'), g('C')])), (6, 2, device(2))],
        )
    } else {
        link(
            Buf::new()
                .u16(2)
                .u16(0)
                .u16(0x0040)
                .u16(2)
                .u16(0)
                .u16(0)
                .done(),
            vec![
                (2, 2, coverage1(&[g('A'), g('B')])),
                (8, 2, device(1)),
                (10, 2, device(2)),
            ],
        )
    };
    layout_table(&[(b"kern", &[0])], &[(1, single)])
}

#[test]
fn gpos_single1_variation_index_retained_after_glyph_filter_is_remapped() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", singlepos_with_variation_index(1)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("BC")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 1);
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
}

#[test]
fn gpos_single2_variation_index_uses_only_kept_value_record() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", singlepos_with_variation_index(2)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("B")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 1);
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
}

#[test]
fn gpos_single_variation_index_is_removed_by_no_hinting() {
    for format in [1, 2] {
        let data = font_with(vec![
            (b"GDEF", gdef_with_referenced_store(&[2])),
            (b"GPOS", singlepos_with_variation_index(format)),
        ]);
        let font = Font::new(&data, 0).unwrap();
        let input = chars("B").with_flags(Flags::NO_HINTING);
        let out = subset(&font, &input).unwrap();
        let gpos = out_table(&out, b"GPOS").unwrap();
        assert!(!gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
    }
}

#[test]
fn copied_gdef_uses_single_index_remap_like_harfbuzz() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", singlepos_with_variation_index(1)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let input = chars("BC").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"GDEF").to_u32());
    });
    let out = subset(&font, &input).unwrap();
    assert_eq!(out_table(&out, b"GDEF"), out_table(&data, b"GDEF"));
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
}

#[test]
fn gpos_single_variation_index_combines_with_gdef_caret() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[0])),
        (b"GPOS", singlepos_with_variation_index(1)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("ABC")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 2);
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 1, 0x80, 0]));
}

#[test]
fn gpos_single_variation_index_drops_with_lookup_or_glyph() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", singlepos_with_variation_index(1)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    assert!(out_table(&subset(&font, &chars("D")).unwrap(), b"GDEF").is_none());
    let input = chars("BC").map_set(SetKind::LayoutFeatures, |set| {
        set.clear();
        set.add(Tag::new(b"liga").to_u32());
    });
    assert!(out_table(&subset(&font, &input).unwrap(), b"GDEF").is_none());
}

#[test]
fn gpos_cursive_variation_index_is_remapped() {
    let device = Buf::new().u16(0).u16(2).u16(0x8000).done();
    let anchor = link(
        Buf::new().u16(3).i16(0).i16(0).u16(0).u16(0).done(),
        vec![(6, 2, device)],
    );
    let cursive = link(
        Buf::new().u16(1).u16(0).u16(1).u16(0).u16(0).done(),
        vec![(2, 2, coverage1(&[g('B')])), (6, 2, anchor)],
    );
    let gpos = layout_table(&[(b"curs", &[0])], &[(3, cursive)]);
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", gpos),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("B")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 1);
}

fn anchor3_varidx(inner: u16) -> Vec<u8> {
    let device = Buf::new().u16(0).u16(inner).u16(0x8000).done();
    link(
        Buf::new().u16(3).i16(10).i16(20).u16(0).u16(0).done(),
        vec![(6, 2, device)],
    )
}

fn anchor3_both_varidx(x: u16, y: u16) -> Vec<u8> {
    link(
        Buf::new().u16(3).i16(10).i16(20).u16(0).u16(0).done(),
        vec![
            (6, 2, Buf::new().u16(0).u16(x).u16(0x8000).done()),
            (8, 2, Buf::new().u16(0).u16(y).u16(0x8000).done()),
        ],
    )
}

fn gpos_anchor_lookup(kind: u16) -> Vec<u8> {
    let subtable = if kind == 3 {
        link(
            Buf::new()
                .u16(1)
                .u16(0)
                .u16(2)
                .u16(0)
                .u16(0)
                .u16(0)
                .u16(0)
                .done(),
            vec![
                (2, 2, coverage1(&[g('A'), g('B')])),
                (6, 2, anchor3_varidx(1)),
                (10, 2, anchor3_varidx(2)),
            ],
        )
    } else {
        let marks = link(
            Buf::new().u16(2).u16(0).u16(0).u16(0).u16(0).done(),
            vec![(4, 2, anchor3_varidx(0)), (8, 2, anchor3_varidx(1))],
        );
        let bases = if kind == 5 {
            let attach = |inner| {
                link(
                    Buf::new().u16(1).u16(0).done(),
                    vec![(2, 2, anchor3_varidx(inner))],
                )
            };
            link(
                Buf::new().u16(2).u16(0).u16(0).done(),
                vec![(2, 2, attach(0)), (4, 2, attach(2))],
            )
        } else {
            link(
                Buf::new().u16(2).u16(0).u16(0).done(),
                vec![(2, 2, anchor3_varidx(0)), (4, 2, anchor3_varidx(2))],
            )
        };
        link(
            Buf::new().u16(1).u16(0).u16(0).u16(1).u16(0).u16(0).done(),
            vec![
                (2, 2, coverage1(&[g('A'), g('B')])),
                (4, 2, coverage1(&[g('C'), g('D')])),
                (8, 2, marks),
                (10, 2, bases),
            ],
        )
    };
    let feature = if kind == 3 { b"curs" } else { b"mark" };
    layout_table(&[(feature, &[0])], &[(kind, subtable)])
}

fn mark_base_two_classes() -> Vec<u8> {
    let marks = link(
        Buf::new().u16(2).u16(0).u16(0).u16(1).u16(0).done(),
        vec![(4, 2, anchor3_varidx(0)), (8, 2, anchor3_varidx(1))],
    );
    let bases = link(
        Buf::new().u16(2).u16(0).u16(0).u16(0).u16(0).done(),
        vec![(2, 2, anchor3_varidx(0)), (8, 2, anchor3_varidx(2))],
    );
    let subtable = link(
        Buf::new().u16(1).u16(0).u16(0).u16(2).u16(0).u16(0).done(),
        vec![
            (2, 2, coverage1(&[g('A'), g('B')])),
            (4, 2, coverage1(&[g('C'), g('D')])),
            (8, 2, marks),
            (10, 2, bases),
        ],
    );
    layout_table(&[(b"mark", &[0])], &[(4, subtable)])
}

fn assert_anchor_subset(kind: u16, expected_items: u16) {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[0])),
        (b"GPOS", gpos_anchor_lookup(kind)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("BD")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, expected_items);
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
}

#[test]
fn gpos_cursive_anchor_variation_index_follows_kept_glyph() {
    assert_anchor_subset(3, 1);
}

#[test]
fn gpos_cursive_anchor_variation_index_remaps_both_devices() {
    let cursive = link(
        Buf::new().u16(1).u16(0).u16(1).u16(0).u16(0).done(),
        vec![
            (2, 2, coverage1(&[g('B')])),
            (6, 2, anchor3_both_varidx(2, 1)),
        ],
    );
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[0])),
        (b"GPOS", layout_table(&[(b"curs", &[0])], &[(3, cursive)])),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("B")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 2);
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 1, 0x80, 0]));
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
}

#[test]
fn gpos_mark_base_anchor_variation_index_follows_kept_rows() {
    assert_anchor_subset(4, 2);
}

#[test]
fn gpos_mark_lig_anchor_variation_index_follows_kept_rows() {
    assert_anchor_subset(5, 2);
}

#[test]
fn gpos_mark_mark_anchor_variation_index_follows_kept_rows() {
    assert_anchor_subset(6, 2);
}

#[test]
fn gpos_mark_base_anchor_variation_index_follows_kept_class_column() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[0])),
        (b"GPOS", mark_base_two_classes()),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("BD")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 2);
}

#[test]
fn gpos_anchor_variation_index_survives_no_hinting() {
    for kind in [3, 4, 5, 6] {
        let data = font_with(vec![
            (b"GDEF", gdef_with_referenced_store(&[0])),
            (b"GPOS", gpos_anchor_lookup(kind)),
        ]);
        let font = Font::new(&data, 0).unwrap();
        let out = subset(&font, &chars("BD").with_flags(Flags::NO_HINTING)).unwrap();
        let gpos = out_table(&out, b"GPOS").unwrap();
        assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
    }
}

#[test]
fn copied_gdef_uses_anchor_index_remap_like_harfbuzz() {
    for kind in [3, 4, 5, 6] {
        let data = font_with(vec![
            (b"GDEF", gdef_with_referenced_store(&[0])),
            (b"GPOS", gpos_anchor_lookup(kind)),
        ]);
        let font = Font::new(&data, 0).unwrap();
        let input = chars("BD").map_set(SetKind::NoSubsetTables, |set| {
            set.add(Tag::new(b"GDEF").to_u32());
        });
        let out = subset(&font, &input).unwrap();
        assert_eq!(out_table(&out, b"GDEF"), out_table(&data, b"GDEF"));
        let gpos = out_table(&out, b"GPOS").unwrap();
        assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
    }
}

#[test]
fn gpos_anchor_variation_index_drops_with_lookup_or_glyph() {
    for kind in [3, 4, 5, 6] {
        let data = font_with(vec![
            (b"GDEF", gdef_with_referenced_store(&[0])),
            (b"GPOS", gpos_anchor_lookup(kind)),
        ]);
        let font = Font::new(&data, 0).unwrap();
        let filtered_lookup = chars("BD").map_set(SetKind::LayoutFeatures, |set| {
            set.clear();
            set.add(Tag::new(b"liga").to_u32());
        });
        assert!(out_table(&subset(&font, &filtered_lookup).unwrap(), b"GDEF").is_none());
        assert!(out_table(&subset(&font, &chars("E")).unwrap(), b"GDEF").is_none());
    }
}

#[test]
fn gpos_pair_variation_index_retained_after_layout_filter_is_remapped() {
    // GDEF's caret on A is dropped. PairPos on B+C keeps row 2.
    let gdef = gdef_with_referenced_store(&[2]);
    let gpos = pairpos_with_variation_index(2);
    let data = font_with(vec![(b"GDEF", gdef), (b"GPOS", gpos)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("BC")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 1);
    let gpos = out_table(&out, b"GPOS").unwrap();
    let lookup = follow(follow(&gpos, 8), 2);
    let pair = follow(lookup, 6);
    let pair_set = follow(pair, 10);
    let device = follow(pair_set, 4);
    assert_eq!(&device[..6], &[0, 0, 0, 0, 0x80, 0]);
}

fn pairpos_with_variation_index(inner: u16) -> Vec<u8> {
    let varidx = Buf::new().u16(0).u16(inner).u16(0x8000).done();
    let pair_set = link(
        Buf::new().u16(1).u16(g('C')).u16(0).done(),
        vec![(4, 2, varidx)],
    );
    let pair = link(
        Buf::new()
            .u16(1)
            .u16(0)
            .u16(0x0040)
            .u16(0)
            .u16(1)
            .u16(0)
            .done(),
        vec![(2, 2, coverage1(&[g('B')])), (10, 2, pair_set)],
    );
    layout_table(&[(b"kern", &[0])], &[(2, pair)])
}

fn pairpos2_with_variation_index(inner: u16) -> Vec<u8> {
    let varidx = Buf::new().u16(0).u16(inner).u16(0x8000).done();
    let pair = link(
        Buf::new()
            .u16(2)
            .u16(0)
            .u16(0x0040)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(2)
            .u16(2)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .done(),
        vec![
            (2, 2, coverage1(&[g('B')])),
            (8, 2, class_def2(&[(g('B'), g('B'), 1)])),
            (10, 2, class_def2(&[(g('C'), g('C'), 1)])),
            (22, 2, varidx),
        ],
    );
    layout_table(&[(b"kern", &[0])], &[(2, pair)])
}

#[test]
fn gpos_pair2_variation_index_follows_kept_classes() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", pairpos2_with_variation_index(2)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("BC")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 1);
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
}

#[test]
fn gpos_pair2_variation_index_survives_no_hinting() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", pairpos2_with_variation_index(2)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let input = chars("BC").with_flags(Flags::NO_HINTING);
    let out = subset(&font, &input).unwrap();
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
}

#[test]
fn gpos_pair2_variation_index_drops_with_class_two() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", pairpos2_with_variation_index(2)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("B")).unwrap();
    assert!(out_table(&out, b"GDEF").is_none());
}

#[test]
fn copied_gdef_uses_pair_index_remap_like_harfbuzz() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", pairpos_with_variation_index(2)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let input = chars("BC").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"GDEF").to_u32());
    });
    let out = subset(&font, &input).unwrap();
    assert_eq!(out_table(&out, b"GDEF"), out_table(&data, b"GDEF"));
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert!(gpos.windows(6).any(|w| w == [0, 0, 0, 0, 0x80, 0]));
}

#[test]
fn gdef_store_with_empty_mark_sets_zeros_removed_offset() {
    let mut gdef = gdef_with_referenced_store(&[2]);
    let mark_sets_offset = u16::try_from(gdef.len()).unwrap();
    gdef[12..14].copy_from_slice(&mark_sets_offset.to_be_bytes());
    gdef.extend_from_slice(&[0, 1, 0, 0]);
    let data = font_with(vec![(b"GDEF", gdef)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("A")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    assert_eq!(u16_at(&gdef, 12), 0);
}

#[test]
fn gpos_pair_variation_index_dropped_with_second_glyph() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", pairpos_with_variation_index(2)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("B")).unwrap();
    assert!(out_table(&out, b"GDEF").is_none());
}

#[test]
fn gpos_pair_variation_index_dropped_with_feature() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[2])),
        (b"GPOS", pairpos_with_variation_index(2)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let input = chars("BC").map_set(SetKind::LayoutFeatures, |set| {
        set.clear();
        set.add(Tag::new(b"liga").to_u32());
    });
    let out = subset(&font, &input).unwrap();
    assert!(out_table(&out, b"GDEF").is_none());
}

#[test]
fn gpos_pair_variation_index_combines_with_gdef_caret() {
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[0])),
        (b"GPOS", pairpos_with_variation_index(2)),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("ABC")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 2);
    let gpos = out_table(&out, b"GPOS").unwrap();
    let pair = follow(follow(follow(&gpos, 8), 2), 6);
    let device = follow(follow(pair, 10), 4);
    assert_eq!(&device[..6], &[0, 0, 0, 1, 0x80, 0]);
}

#[test]
fn gdef_store_with_math_constant_variation_index_is_remapped() {
    let gdef = gdef_with_referenced_store(&[0]);
    let varidx = Buf::new().u16(0).u16(2).u16(0x8000).done();
    let constants = link(vec![0; 214], vec![(10, 2, varidx)]);
    let math = link(
        Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done(),
        vec![(4, 2, constants)],
    );
    let data = font_with(vec![(b"GDEF", gdef), (b"MATH", math)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("A")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 2);
    let math = out_table(&out, b"MATH").unwrap();
    let device = follow(follow(&math, 4), 10);
    assert_eq!(&device[..6], &[0, 0, 0, 1, 0x80, 0]);
    // The MATH writer still remaps its device indices when GDEF is copied.
    let copy_gdef = chars("A").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"GDEF").to_u32());
    });
    let out = subset(&font, &copy_gdef).unwrap();
    assert_eq!(out_table(&out, b"GDEF"), out_table(&data, b"GDEF"));
    let math = out_table(&out, b"MATH").unwrap();
    assert_eq!(&follow(follow(&math, 4), 10)[..6], &[0, 0, 0, 1, 0x80, 0]);
    let copied_math_without_gdef = chars("A")
        .map_set(SetKind::NoSubsetTables, |set| {
            set.add(Tag::new(b"MATH").to_u32())
        })
        .map_set(SetKind::DropTables, |set| {
            set.add(Tag::new(b"GDEF").to_u32())
        });
    let out = subset(&font, &copied_math_without_gdef).unwrap();
    assert!(out_table(&out, b"GDEF").is_none());
    assert_eq!(out_table(&out, b"MATH"), out_table(&data, b"MATH"));
}

#[test]
fn copied_math_with_an_unchanged_variation_index_keeps_its_gdef_row() {
    let input = chars("A").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"MATH").to_u32());
    });
    for inner in [1, 2] {
        let device = Buf::new().u16(0).u16(inner).u16(0x8000).done();
        let constants = link(vec![0; 214], vec![(10, 2, device)]);
        let math = link(
            Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done(),
            vec![(4, 2, constants)],
        );
        let data = font_with(vec![
            (b"GDEF", gdef_with_referenced_store(&[0])),
            (b"MATH", math),
        ]);
        let font = Font::new(&data, 0).unwrap();
        let out = subset(&font, &input).unwrap();
        assert_eq!(out_table(&out, b"MATH"), out_table(&data, b"MATH"));
        let gdef = out_table(&out, b"GDEF").unwrap();
        let gdef = sofel_font::read::gdef::Gdef::new(&gdef).unwrap();
        assert_eq!(
            gdef.variation_store()
                .unwrap()
                .unwrap()
                .item_data(0)
                .unwrap()
                .item_count,
            2
        );
    }
}

#[test]
fn adr0022_negative_gpos_advance_is_not_a_variation_index() {
    let gdef = gdef_with_unused_store(class_def2(&[(1, 5, 1)]));
    let position = link(
        Buf::new().u16(1).u16(0).u16(4).i16(i16::MIN).done(),
        vec![(2, 2, coverage1(&[g('A')]))],
    );
    let gpos = layout_table(&[(b"kern", &[0])], &[(1, position)]);
    let data = font_with(vec![(b"GDEF", gdef), (b"GPOS", gpos)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("A")).unwrap();
    let gpos = out_table(&out, b"GPOS").unwrap();
    let lookup_list = follow(&gpos, 8);
    let lookup = follow(lookup_list, 2);
    let single = follow(lookup, 6);
    assert_eq!(u16_at(single, 6), 0x8000);
    assert_eq!(
        &out_table(&out, b"GDEF").unwrap()[..4],
        &0x10000u32.to_be_bytes()
    );
}

fn gsub_with_feature_condition(condition: Vec<u8>) -> Vec<u8> {
    let mut gsub = gsubgpos(
        0x0001_0001,
        script_list(vec![(b"DFLT", script(lang_sys(0xffff, &[0]), vec![]))]),
        feature_list(&[(b"liga", &[0])]),
        lookup_list(
            vec![
                lookup(1, 0, vec![single(&[1], 1)], None),
                lookup(1, 0, vec![single(&[1], 2)], None),
            ],
            false,
        ),
    );
    let fv_at = u32::try_from(gsub.len()).unwrap();
    gsub[10..14].copy_from_slice(&fv_at.to_be_bytes());
    let conditions = link(Buf::new().u16(1).u32(0).done(), vec![(2, 4, condition)]);
    let replacement = Buf::new().u16(0).u16(1).u16(1).done();
    let substitutions = link(
        Buf::new().u32(0x10000).u16(1).u16(0).u32(0).done(),
        vec![(8, 4, replacement)],
    );
    let fv = link(
        Buf::new().u32(0x10000).u32(1).u32(0).u32(0).done(),
        vec![(8, 4, conditions), (12, 4, substitutions)],
    );
    gsub.extend(fv);
    gsub
}

#[test]
fn adr0022_value_condition_retains_and_remaps_gdef_delta() {
    let condition = Buf::new().u16(2).i16(-7).u32(2).done();
    let data = font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[])),
        (b"GSUB", gsub_with_feature_condition(condition)),
    ]);
    let out = subset(&Font::new(&data, 0).unwrap(), &chars("ABC")).unwrap();
    let gsub = out_table(&out, b"GSUB").unwrap();
    let offset = u32::from_be_bytes(gsub[10..14].try_into().unwrap()) as usize;
    let view =
        sofel_font::read::feature_variations::FeatureVariations::new(&gsub[offset..]).unwrap();
    let set = view.record(0).unwrap().conditions().unwrap().unwrap();
    assert_eq!(set.condition(0).unwrap().unwrap().value(), Some((-7, 0)));
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 1);
}

#[test]
fn adr0022_boolean_conditions_keep_nested_value_indices() {
    for format in [3u16, 4, 5] {
        let mut condition = format.to_be_bytes().to_vec();
        if format != 5 {
            condition.push(1);
        }
        condition.extend([0, 0, if format == 5 { 5 } else { 6 }]);
        condition.extend(Buf::new().u16(2).i16(-7).u32(2).done());
        let data = font_with(vec![
            (b"GDEF", gdef_with_referenced_store(&[])),
            (b"GSUB", gsub_with_feature_condition(condition)),
        ]);
        let out = subset(&Font::new(&data, 0).unwrap(), &chars("ABC")).unwrap();
        let gsub = out_table(&out, b"GSUB").unwrap();
        let offset = u32::from_be_bytes(gsub[10..14].try_into().unwrap()) as usize;
        let view =
            sofel_font::read::feature_variations::FeatureVariations::new(&gsub[offset..]).unwrap();
        let set = view.record(0).unwrap().conditions().unwrap().unwrap();
        let expression = set.condition(0).unwrap().unwrap();
        assert_eq!(expression.format(), format);
        assert_eq!(expression.child(0).unwrap().unwrap().value(), Some((-7, 0)));
    }
}

#[test]
fn adr0022_null_condition_serializes_as_true() {
    let mut gsub = gsub_with_feature_condition(vec![0, 0]);
    let offset = u32::from_be_bytes(gsub[10..14].try_into().unwrap()) as usize;
    let set =
        offset + u32::from_be_bytes(gsub[offset + 8..offset + 12].try_into().unwrap()) as usize;
    gsub[set + 2..set + 6].fill(0);
    let data = font_with(vec![(b"GSUB", gsub)]);
    let out = subset(&Font::new(&data, 0).unwrap(), &chars("ABC")).unwrap();
    let bytes = out_table(&out, b"GSUB").unwrap();
    let start = u32::from_be_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let fv = sofel_font::read::feature_variations::FeatureVariations::new(&bytes[start..]).unwrap();
    let set = fv.record(0).unwrap().conditions().unwrap().unwrap();
    assert_eq!(
        set.condition(0).unwrap().unwrap().value(),
        Some((1, u32::MAX))
    );
}

#[test]
fn adr0022_copied_gpos_condition_checks_gdef_reference_without_device() {
    for index in [u32::MAX, 2] {
        let template = gsub_with_feature_condition(Buf::new().u16(2).i16(-7).u32(index).done());
        let fv_at = u32::from_be_bytes(template[10..14].try_into().unwrap()) as usize;
        let position = vec![0, 1, 0, 8, 0, 4, 0, 12, 0, 1, 0, 1, 0, 1];
        let mut gpos = gsubgpos(
            0x10001,
            script_list(vec![(b"DFLT", script(lang_sys(0xffff, &[0]), vec![]))]),
            feature_list(&[(b"kern", &[0])]),
            lookup_list(
                vec![
                    lookup(1, 0, vec![position.clone()], None),
                    lookup(1, 0, vec![position], None),
                ],
                false,
            ),
        );
        let offset = gpos.len() as u32;
        gpos[10..14].copy_from_slice(&offset.to_be_bytes());
        gpos.extend(&template[fv_at..]);
        let data = font_with(vec![
            (b"GPOS", gpos.clone()),
            (b"GDEF", gdef_with_referenced_store(&[])),
        ]);
        let input = chars("ABC").map_set(SetKind::NoSubsetTables, |set| {
            set.add(Tag::new(b"GPOS").to_u32());
        });
        let out = subset(&Font::new(&data, 0).unwrap(), &input).unwrap();
        assert_eq!(out_table(&out, b"GPOS").unwrap(), gpos);
    }
}

#[test]
fn adr0022_copied_gsub_value_condition_checks_gdef_reference() {
    for index in [u32::MAX, 2] {
        let value = Buf::new().u16(2).i16(-7).u32(index).done();
        // AND and OR share their two child offsets; NOT wraps the value.
        let mut nested = vec![
            0, 3, 2, 0, 0, 9, 0, 0, 9, 0, 4, 2, 0, 0, 9, 0, 0, 9, 0, 5, 0, 0, 5,
        ];
        nested.extend(&value);
        let mut lookup_gsub = gsub_with_feature_condition(value.clone());
        let fv_at = u32::from_be_bytes(lookup_gsub[10..14].try_into().unwrap()) as usize;
        lookup_gsub.truncate(fv_at);
        let conditions = link(
            Buf::new().u32(0x10000).u16(0).u32(1).u32(0).u32(0).done(),
            vec![(10, 4, value.clone()), (14, 4, vec![0, 1, 0, 0])],
        );
        lookup_gsub.extend(link(
            Buf::new().u32(0x10001).u32(0).u32(1).u16(0).u32(0).done(),
            vec![(14, 4, conditions)],
        ));
        for gsub in [
            gsub_with_feature_condition(value),
            gsub_with_feature_condition(nested),
            lookup_gsub,
        ] {
            let data = font_with(vec![
                (b"GSUB", gsub.clone()),
                (b"GDEF", gdef_with_referenced_store(&[])),
            ]);
            let input = chars("ABC").map_set(SetKind::NoSubsetTables, |set| {
                set.add(Tag::new(b"GSUB").to_u32());
            });
            let out = subset(&Font::new(&data, 0).unwrap(), &input).unwrap();
            assert_eq!(out_table(&out, b"GSUB").unwrap(), gsub);
        }
    }
}

#[test]
fn adr0022_value_condition_without_variation_keeps_signed_default() {
    for default in [-7, 0, 8] {
        let condition = Buf::new().u16(2).i16(default).u32(u32::MAX).done();
        let data = font_with(vec![(b"GSUB", gsub_with_feature_condition(condition))]);
        let out = subset(&Font::new(&data, 0).unwrap(), &chars("ABC")).unwrap();
        let gsub = out_table(&out, b"GSUB").unwrap();
        let offset = u32::from_be_bytes(gsub[10..14].try_into().unwrap()) as usize;
        let view =
            sofel_font::read::feature_variations::FeatureVariations::new(&gsub[offset..]).unwrap();
        let set = view.record(0).unwrap().conditions().unwrap().unwrap();
        assert_eq!(
            set.condition(0).unwrap().unwrap().value(),
            Some((default, u32::MAX))
        );
    }
}

#[test]
fn adr0022_gsub_axis_range_can_survive_gdef_store_subsetting() {
    let gdef = gdef_with_unused_store(class_def2(&[(1, 5, 1)]));
    let condition = Buf::new().u16(1).u16(0).i16(0).i16(0x4000).done();
    let gsub = gsub_with_feature_condition(condition);
    let data = font_with(vec![(b"GDEF", gdef), (b"GSUB", gsub)]);
    let font = Font::new(&data, 0).unwrap();
    let copied = chars("ABC").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"GSUB").to_u32());
    });
    let copied_out = subset(&font, &copied).unwrap();
    assert_eq!(out_table(&copied_out, b"GSUB"), out_table(&data, b"GSUB"));
    assert_eq!(
        &out_table(&copied_out, b"GDEF").unwrap()[..4],
        &0x10000u32.to_be_bytes()
    );
    let out = subset(&font, &chars("ABC")).unwrap();
    let gsub = out_table(&out, b"GSUB").unwrap();
    let offset = u32::from_be_bytes(gsub[10..14].try_into().unwrap()) as usize;
    let view =
        sofel_font::read::feature_variations::FeatureVariations::new(&gsub[offset..]).unwrap();
    let record = view.record(0).unwrap();
    let set = record.conditions().unwrap().unwrap();
    assert_eq!(set.condition(0).unwrap().unwrap().format(), 1);
    assert_eq!(record.substitutions().unwrap().unwrap().len(), 1);
    let gdef = out_table(&out, b"GDEF").unwrap();
    assert_eq!(&gdef[..4], &0x10000u32.to_be_bytes());
}

#[test]
fn adr0109_i1_math_index_without_gdef_row_is_malformed() {
    let gdef = gdef_with_referenced_store(&[0]);
    let varidx = Buf::new().u16(0).u16(3).u16(0x8000).done();
    let constants = link(vec![0; 214], vec![(10, 2, varidx)]);
    let math = link(
        Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done(),
        vec![(4, 2, constants)],
    );
    let data = font_with(vec![(b"GDEF", gdef), (b"MATH", math)]);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        subset(&font, &chars("A")),
        Err(SubsetError::Malformed {
            tag: Tag::new(b"MATH")
        })
    );
}

#[test]
fn gdef_store_with_math_glyph_info_variation_index_follows_kept_glyphs() {
    let gdef = gdef_with_referenced_store(&[0]);
    let first_varidx = Buf::new().u16(0).u16(1).u16(0x8000).done();
    let second_varidx = Buf::new().u16(0).u16(2).u16(0x8000).done();
    let value_table = link(
        Buf::new()
            .u16(0)
            .u16(2)
            .i16(10)
            .u16(0)
            .i16(20)
            .u16(0)
            .done(),
        vec![
            (0, 2, coverage1(&[1, 2])),
            (6, 2, first_varidx),
            (10, 2, second_varidx),
        ],
    );
    let glyph_info = link(vec![0; 8], vec![(0, 2, value_table)]);
    let math = link(
        Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done(),
        vec![(6, 2, glyph_info)],
    );
    let data = font_with(vec![(b"GDEF", gdef), (b"MATH", math)]);
    fixture_input::export("gdef-copied-math-glyph-info-hb15.otf", &data).unwrap();
    let font = Font::new(&data, 0).unwrap();
    // Copying MATH retains both glyph corrections when selecting GDEF rows.
    let copy_math = chars("A").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"MATH").to_u32());
    });
    let copied = subset(&font, &copy_math).unwrap();
    assert_eq!(
        copied,
        include_bytes!("data/gdef-copied-math-glyph-info-hb15.otf")
    );
    assert_eq!(out_table(&copied, b"MATH"), out_table(&data, b"MATH"));
    let copied_gdef = out_table(&copied, b"GDEF").unwrap();
    let copied_store = sofel_font::read::gdef::Gdef::new(&copied_gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(copied_store.item_data(0).unwrap().item_count, 2);
    for (text, retained_index, item_count) in [("A", 1, 2), ("B", 0, 1)] {
        let out = subset(&font, &chars(text)).unwrap();
        let gdef = out_table(&out, b"GDEF").unwrap();
        let store = sofel_font::read::gdef::Gdef::new(&gdef)
            .unwrap()
            .variation_store()
            .unwrap()
            .unwrap();
        assert_eq!(store.item_data(0).unwrap().item_count, item_count);
        let math = out_table(&out, b"MATH").unwrap();
        let info = follow(&math, 6);
        let values = follow(info, 0);
        assert_eq!(u16_at(values, 2), 1);
        let device = follow(values, 6);
        assert_eq!(&device[..6], &[0, 0, 0, retained_index, 0x80, 0]);
    }
}

#[test]
fn gdef_store_with_math_top_accent_variation_index_is_remapped() {
    let gdef = gdef_with_referenced_store(&[0]);
    let varidx = Buf::new().u16(0).u16(2).u16(0x8000).done();
    let value_table = link(
        Buf::new().u16(0).u16(1).i16(20).u16(0).done(),
        vec![(0, 2, coverage1(&[2])), (6, 2, varidx)],
    );
    let glyph_info = link(vec![0; 8], vec![(2, 2, value_table)]);
    let math = link(
        Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done(),
        vec![(6, 2, glyph_info)],
    );
    let data = font_with(vec![(b"GDEF", gdef), (b"MATH", math)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("B")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let store = sofel_font::read::gdef::Gdef::new(&gdef)
        .unwrap()
        .variation_store()
        .unwrap()
        .unwrap();
    assert_eq!(store.item_data(0).unwrap().item_count, 1);
    let math = out_table(&out, b"MATH").unwrap();
    let device = follow(follow(follow(&math, 6), 2), 6);
    assert_eq!(&device[..6], &[0, 0, 0, 0, 0x80, 0]);
}

#[test]
fn gdef_store_with_math_kern_variation_index_is_remapped() {
    let gdef = gdef_with_referenced_store(&[0]);
    let varidx = Buf::new().u16(0).u16(2).u16(0x8000).done();
    let kern = link(
        Buf::new().u16(0).i16(10).u16(0).done(),
        vec![(4, 2, varidx)],
    );
    let dropped_varidx = Buf::new().u16(0).u16(1).u16(0x8000).done();
    let second_kern = link(
        Buf::new().u16(0).i16(20).u16(0).done(),
        vec![(4, 2, dropped_varidx)],
    );
    let kern_info = link(
        Buf::new()
            .u16(0)
            .u16(2)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .done(),
        vec![
            (0, 2, coverage1(&[1, 2])),
            (4, 2, kern),
            (12, 2, second_kern),
        ],
    );
    let glyph_info = link(vec![0; 8], vec![(6, 2, kern_info)]);
    let math = link(
        Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done(),
        vec![(6, 2, glyph_info)],
    );
    let data = font_with(vec![(b"GDEF", gdef), (b"MATH", math)]);
    let font = Font::new(&data, 0).unwrap();
    for (text, retained_index, item_count) in [("A", 1, 2), ("B", 0, 1)] {
        let out = subset(&font, &chars(text)).unwrap();
        let gdef = out_table(&out, b"GDEF").unwrap();
        let store = sofel_font::read::gdef::Gdef::new(&gdef)
            .unwrap()
            .variation_store()
            .unwrap()
            .unwrap();
        assert_eq!(store.item_data(0).unwrap().item_count, item_count);
        let math = out_table(&out, b"MATH").unwrap();
        let device = follow(follow(follow(follow(&math, 6), 6), 4), 4);
        assert_eq!(&device[..6], &[0, 0, 0, retained_index, 0x80, 0]);
    }
}

#[test]
fn gdef_store_with_math_assembly_variation_index_is_remapped() {
    let gdef = gdef_with_referenced_store(&[0]);
    let varidx = Buf::new().u16(0).u16(2).u16(0x8000).done();
    let assembly = link(
        Buf::new().i16(10).u16(0).u16(0).done(),
        vec![(2, 2, varidx)],
    );
    let construction = link(Buf::new().u16(0).u16(0).done(), vec![(0, 2, assembly)]);
    let second_varidx = Buf::new().u16(0).u16(1).u16(0x8000).done();
    let second_assembly = link(
        Buf::new().i16(20).u16(0).u16(0).done(),
        vec![(2, 2, second_varidx)],
    );
    let second_construction = link(
        Buf::new().u16(0).u16(0).done(),
        vec![(0, 2, second_assembly)],
    );
    let variants = link(
        Buf::new()
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(1)
            .u16(1)
            .u16(0)
            .u16(0)
            .done(),
        vec![
            (2, 2, coverage1(&[1])),
            (4, 2, coverage1(&[2])),
            (10, 2, construction),
            (12, 2, second_construction),
        ],
    );
    let math = link(
        Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done(),
        vec![(8, 2, variants)],
    );
    let data = font_with(vec![(b"GDEF", gdef), (b"MATH", math)]);
    let font = Font::new(&data, 0).unwrap();
    for (text, retained_index, item_count) in [("A", 1, 2), ("B", 0, 1)] {
        let out = subset(&font, &chars(text)).unwrap();
        let gdef = out_table(&out, b"GDEF").unwrap();
        let store = sofel_font::read::gdef::Gdef::new(&gdef)
            .unwrap()
            .variation_store()
            .unwrap()
            .unwrap();
        assert_eq!(store.item_data(0).unwrap().item_count, item_count);
        let math = out_table(&out, b"MATH").unwrap();
        let device = follow(follow(follow(follow(&math, 8), 10), 0), 2);
        assert_eq!(&device[..6], &[0, 0, 0, retained_index, 0x80, 0]);
    }
}

#[test]
fn unreadable_feature_variations_with_gdef_store_is_malformed() {
    let gdef = gdef_with_unused_store(class_def2(&[(1, 5, 1)]));
    let gsub = Buf::new()
        .u32(0x0001_0001)
        .u16(0)
        .u16(0)
        .u16(0)
        .u32(14)
        .done();
    let data = font_with(vec![(b"GDEF", gdef), (b"GSUB", gsub)]);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        subset(&font, &chars("A")),
        Err(SubsetError::Malformed {
            tag: Tag::new(b"GSUB")
        })
    );
}

fn gdef_with_referenced_store(indices: &[u16]) -> Vec<u8> {
    gdef_with_referenced_store_at(0, indices)
}

fn gdef_with_referenced_store_at(outer: u16, indices: &[u16]) -> Vec<u8> {
    let mut glyph = Buf::new().u16(u16::try_from(indices.len()).unwrap());
    for _ in indices {
        glyph = glyph.u16(0);
    }
    let glyph = link(
        glyph.done(),
        indices
            .iter()
            .enumerate()
            .map(|(i, &inner)| {
                let varidx = Buf::new().u16(outer).u16(inner).u16(0x8000).done();
                let caret = link(
                    Buf::new().u16(3).i16(10).u16(0).done(),
                    vec![(4, 2, varidx)],
                );
                (2 + 2 * i, 2, caret)
            })
            .collect(),
    );
    let carets = link(
        Buf::new().u16(0).u16(1).u16(0).done(),
        vec![(0, 2, coverage1(&[1])), (4, 2, glyph)],
    );
    let regions = Buf::new()
        .u16(1)
        .u16(1)
        .i16(0)
        .i16(0x4000)
        .i16(0x4000)
        .done();
    let items = Buf::new()
        .u16(3)
        .u16(1)
        .u16(1)
        .u16(0)
        .i16(5)
        .i16(7)
        .i16(9)
        .done();
    let store = if outer == 0 {
        link(
            Buf::new().u16(1).u32(0).u16(1).u32(0).done(),
            vec![(2, 4, regions), (8, 4, items)],
        )
    } else {
        let other = Buf::new()
            .u16(3)
            .u16(1)
            .u16(1)
            .u16(0)
            .i16(11)
            .i16(13)
            .i16(15)
            .done();
        link(
            Buf::new().u16(1).u32(0).u16(2).u32(0).u32(0).done(),
            vec![(2, 4, regions), (8, 4, items), (12, 4, other)],
        )
    };
    link(
        Buf::new()
            .u32(0x0001_0003)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u32(0)
            .done(),
        vec![
            (4, 2, class_def2(&[(1, 1, 1)])),
            (8, 2, carets),
            (14, 4, store),
        ],
    )
}

#[test]
fn referenced_gdef_store_renumbers_retained_caret_index() {
    let data = font_with(vec![(b"GDEF", gdef_with_referenced_store(&[2]))]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("A")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let actual = gdef.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        actual,
        "00010003002e00000012000000000000003600060001000c000100010001000100040003000a0006000000008000000100010001000100010000001500010000000c00010000000100000900010001000040004000"
    );
}

#[test]
fn gdef_store_keeps_two_referenced_rows_in_index_order() {
    let data = font_with(vec![(b"GDEF", gdef_with_referenced_store(&[2, 0]))]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("A")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let actual = gdef.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        actual,
        "00010003003c00000012000000000000004400060001000c0001000100010002001200060003000a00060000000080000003000a0006000000018000000100010001000100010000001600010000000c0002000000010000050900010001000040004000"
    );
}

#[test]
fn gdef_store_drops_when_no_referenced_caret_is_retained() {
    let data = font_with(vec![(b"GDEF", gdef_with_referenced_store(&[2]))]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("B")).unwrap();
    assert!(out_table(&out, b"GDEF").is_none());
}

#[test]
fn gdef_store_remaps_second_outer_subtable_to_zero() {
    let data = font_with(vec![(b"GDEF", gdef_with_referenced_store_at(1, &[2]))]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("A")).unwrap();
    let gdef = out_table(&out, b"GDEF").unwrap();
    let actual = gdef.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        actual,
        "00010003002e00000012000000000000003600060001000c000100010001000100040003000a0006000000008000000100010001000100010000001500010000000c00010000000100000f00010001000040004000"
    );
}

#[test]
fn adr0109_i1_gdef_unknown_device_format_is_malformed() {
    let mut gdef = gdef_with_referenced_store(&[2]);
    let at = gdef
        .windows(6)
        .position(|bytes| bytes == [0, 0, 0, 2, 0x80, 0])
        .unwrap();
    gdef.get_mut(at + 4..at + 6)
        .unwrap()
        .copy_from_slice(&4u16.to_be_bytes());
    let data = font_with(vec![(b"GDEF", gdef)]);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        subset(&font, &chars("A")),
        Err(SubsetError::Malformed {
            tag: Tag::new(b"GDEF")
        })
    );
}

fn glyph_class_def(out: &[u8]) -> Vec<u8> {
    let gdef = out_table(out, b"GDEF").unwrap();
    let cd = follow(&gdef, 4);
    let len = match u16_at(cd, 0) {
        1 => 6 + 2 * u16_at(cd, 4) as usize,
        _ => 4 + 6 * u16_at(cd, 2) as usize,
    };
    cd[..len].to_vec()
}

#[test]
fn class_def_formats() {
    // One range of one class: format 2 (10 bytes) beats format 1 (16).
    let data = font_with(vec![(b"GDEF", gdef_with_classes(class_def2(&[(1, 5, 1)])))]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("ABCDE")).unwrap();
    assert_eq!(glyph_class_def(&out), vec![0, 2, 0, 1, 0, 1, 0, 5, 0, 1]);
    // Two glyphs: both formats take 10 bytes and format 1 wins the tie.
    let out = subset(&font, &chars("AC")).unwrap();
    assert_eq!(glyph_class_def(&out), vec![0, 1, 0, 1, 0, 2, 0, 1, 0, 1]);
    // Alternating classes: format 1 (12 bytes) beats three ranges (22).
    let data = font_with(vec![(
        b"GDEF",
        gdef_with_classes(class_def1(1, &[1, 2, 1])),
    )]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("ABC")).unwrap();
    assert_eq!(
        glyph_class_def(&out),
        vec![0, 1, 0, 1, 0, 3, 0, 1, 0, 2, 0, 1]
    );
    // No classified glyph is kept: GDEF has nothing left and is dropped.
    let out = subset(&font, &chars("X")).unwrap();
    assert!(out_table(&out, b"GDEF").is_none());
}

#[test]
fn gpos_kept_glyphs_only() {
    // A SinglePos on A and B; only A is kept.
    let st = link(
        Buf::new().u16(1).u16(0).u16(0x0004).i16(-30).done(),
        vec![(2, 2, coverage1(&[g('A'), g('B')]))],
    );
    let gpos = layout_table(&[(b"kern", &[0])], &[(1, st)]);
    let data = font_with(vec![(b"GPOS", gpos)]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("A")).unwrap();
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert_eq!(first_coverage(&gpos), vec![0, 1, 0, 1, 0, 1]);
    // Nothing positioned is kept: the lookup is kept without subtables
    // and the feature that used it is pruned.
    let out = subset(&font, &chars("Z")).unwrap();
    let gpos = out_table(&out, b"GPOS").unwrap();
    assert_eq!(u16_at(follow(&gpos, 6), 0), 0);
    assert_eq!(u16_at(follow(&gpos, 8), 0), 0);
}

#[test]
fn adr0022_wide_coverage_retains_single_substitutions() {
    for coverage in [
        vec![0, 3, 0, 0, 2, 0, 0, 1, 0, 0, 2],
        vec![0, 4, 0, 0, 1, 0, 0, 1, 0, 0, 2, 0, 0, 0],
    ] {
        let subtable = link(
            Buf::new().u16(1).u16(0).u16(4).done(),
            vec![(2, 2, coverage)],
        );
        let data = font_with(vec![(
            b"GSUB",
            layout_table(&[(b"liga", &[0])], &[(1, subtable)]),
        )]);
        let out = subset(&Font::new(&data, 0).unwrap(), &chars("AB")).unwrap();
        assert_eq!(num_glyphs(&out), 5);
        assert_eq!(
            first_coverage(&out_table(&out, b"GSUB").unwrap()),
            coverage1(&[1, 2])
        );
    }
}

#[test]
fn adr0022_wide_class_definitions_keep_glyph_classes() {
    for classes in [
        vec![0, 3, 0, 0, 1, 0, 0, 2, 0, 0, 1, 0, 0, 1],
        vec![0, 4, 0, 0, 1, 0, 0, 1, 0, 0, 2, 0, 1],
    ] {
        let data = font_with(vec![(b"GDEF", gdef_with_classes(classes))]);
        let out = subset(&Font::new(&data, 0).unwrap(), &chars("AB")).unwrap();
        assert_eq!(glyph_class_def(&out), vec![0, 1, 0, 1, 0, 2, 0, 1, 0, 1]);
    }
}

#[test]
fn adr0022_wide_single_substitution_retains_output_glyphs() {
    for mut st in [
        vec![0, 3, 0, 0, 0, 9, 0, 0, 4],
        vec![0, 4, 0, 0, 0, 15, 0, 0, 2, 0, 0, 5, 0, 0, 6],
    ] {
        st.extend(coverage1(&[1, 2]));
        let data = font_with(vec![(
            b"GSUB",
            layout_table(&[(b"liga", &[0])], &[(1, st)]),
        )]);
        let out = subset(&Font::new(&data, 0).unwrap(), &chars("AB")).unwrap();
        assert_eq!(num_glyphs(&out), 5);
        assert_eq!(
            first_coverage(&out_table(&out, b"GSUB").unwrap()),
            coverage1(&[1, 2])
        );
    }
}

#[test]
fn adr0022_wide_single_position_values_survive_subsetting() {
    for (mut st, expected) in [
        (
            vec![0, 3, 0, 0, 0, 10, 0, 4, 255, 226],
            vec![0, 1, 0, 8, 0, 4, 255, 226],
        ),
        (
            vec![0, 4, 0, 0, 0, 15, 0, 4, 0, 0, 2, 255, 226, 0, 25],
            vec![0, 2, 0, 12, 0, 4, 0, 2, 255, 226, 0, 25],
        ),
    ] {
        st.extend(coverage1(&[1, 2]));
        let data = font_with(vec![(
            b"GPOS",
            layout_table(&[(b"kern", &[0])], &[(1, st)]),
        )]);
        let out = subset(&Font::new(&data, 0).unwrap(), &chars("AB")).unwrap();
        let table = out_table(&out, b"GPOS").unwrap();
        let list = follow(&table, 8);
        assert_eq!(u16_at(list, 0), 1);
        assert!(follow(follow(list, 2), 6).starts_with(&expected));
    }
}

#[test]
fn adr0022_wide_source_keeps_layout_for_low_glyphs() {
    let data = font_with(vec![
        (b"MAXP", vec![0, 0, 80, 0, 1, 0, 1]),
        (
            b"GSUB",
            layout_table(&[(b"liga", &[0])], &[(1, single(&[1, 2], 4))]),
        ),
    ]);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(font.num_glyphs(), 65537);
    let out = subset(&font, &chars("AB")).unwrap();
    assert_eq!(num_glyphs(&out), 5);
    assert_eq!(
        first_coverage(&out_table(&out, b"GSUB").unwrap()),
        coverage1(&[1, 2])
    );
}

#[test]
fn adr0022_wide_source_substitution_maps_high_input_to_compact_ids() {
    // Coverage contains glyph 65536; the 24-bit delta wraps to glyph 1.
    let st = vec![0, 3, 0, 0, 0, 9, 255, 0, 1, 0, 3, 0, 0, 1, 1, 0, 0];
    let data = font_with(vec![
        (b"MAXP", vec![0, 0, 80, 0, 1, 0, 1]),
        (b"GSUB", layout_table(&[(b"liga", &[0])], &[(1, st)])),
    ]);
    let input = Input::new().map_set(SetKind::Glyphs, |set| {
        set.add(65536);
    });
    let out = subset(&Font::new(&data, 0).unwrap(), &input).unwrap();
    assert_eq!(num_glyphs(&out), 3);
    let gsub = out_table(&out, b"GSUB").unwrap();
    assert_eq!(first_coverage(&gsub), coverage1(&[2]));
    let subtable = follow(follow(follow(&gsub, 8), 2), 6);
    assert_eq!(u16_at(subtable, 4), 65535);
}

#[test]
fn adr0022_retained_high_gid_keeps_single_substitution() {
    let st = vec![0, 3, 0, 0, 0, 9, 0, 255, 255, 0, 1, 0, 1, 0, 1];
    let mut tables = sample_tables();
    tables
        .iter_mut()
        .find(|(tag, _)| *tag == b"hmtx")
        .unwrap()
        .1
        .resize(2 * 65537 + 2 * 20, 0);
    let classes = vec![0, 3, 1, 0, 0, 0, 0, 1, 0, 0, 2];
    let axis = AxisSpec {
        tags: Some(vec![*b"romn"]),
        scripts: Some(vec![(
            *b"DFLT",
            Some(ScriptSpec {
                values: Some((0, vec![Some(Coord::F4(-23, 65536, 5))])),
                ..Default::default()
            }),
        )]),
    };
    let anchor = Buf::new().u16(1).i16(-11).i16(29).done();
    let cursive = link(
        Buf::new().u16(2).u32(0).u24(1).u24(0).u24(0).done(),
        vec![(2, 4, vec![0, 3, 0, 0, 1, 1, 0, 0]), (9, 3, anchor.clone())],
    );
    tables.extend([
        (b"GPOS", layout_table(&[(b"curs", &[0])], &[(3, cursive)])),
        (b"BASE", base(Some(&axis), None)),
        (b"GDEF", gdef_with_classes(classes.clone())),
        (b"MAXP", vec![0, 0, 80, 0, 1, 0, 1]),
        (b"GSUB", layout_table(&[(b"liga", &[0])], &[(1, st)])),
    ]);
    tables.sort_by_key(|(tag, _)| **tag);
    let data = sfnt(&tables);
    let input = chars("A").with_flags(Flags::RETAIN_GIDS);
    let out = subset(&Font::new(&data, 0).unwrap(), &input).unwrap();
    assert_eq!(Font::new(&out, 0).unwrap().num_glyphs(), 65537);
    let gpos = out_table(&out, b"GPOS").unwrap();
    let st = follow(follow(follow(&gpos, 8), 2), 6);
    assert_eq!(u16_at(st, 0), 2);
    assert_eq!(&st[6..9], &[0, 0, 1]);
    let entry = u32::from_be_bytes([0, st[9], st[10], st[11]]) as usize;
    assert!(st[entry..].starts_with(&anchor));
    let baseline = out_table(&out, b"BASE").unwrap();
    assert!(
        baseline
            .windows(9)
            .any(|record| record == base_coord(&Coord::F4(-23, 65536, 5)))
    );
    let gdef = out_table(&out, b"GDEF").unwrap();
    assert!(follow(&gdef, 4).starts_with(&classes));
    let gsub = out_table(&out, b"GSUB").unwrap();
    let st = follow(follow(follow(&gsub, 8), 2), 6);
    assert!(st.starts_with(&[0, 3, 0, 0, 0, 9, 0, 255, 255]));
}

#[test]
fn adr0022_wide_multiple_and_alternate_substitutions() {
    for lookup in [2, 3] {
        let seq = vec![0, 0, 2, 0, 0, 5, 0, 0, 6];
        let st = link(
            Buf::new().u16(2).u32(0).u24(1).u24(0).done(),
            vec![(2, 4, coverage1(&[1])), (9, 3, seq)],
        );
        let data = font_with(vec![(
            b"GSUB",
            layout_table(&[(b"liga", &[0])], &[(lookup, st)]),
        )]);
        let out = subset(&Font::new(&data, 0).unwrap(), &chars("A")).unwrap();
        assert_eq!(num_glyphs(&out), 4);
        let gsub = out_table(&out, b"GSUB").unwrap();
        let st = follow(follow(follow(&gsub, 8), 2), 6);
        assert_eq!(u16_at(st, 0), 2);
        let seq = u32::from_be_bytes([0, st[9], st[10], st[11]]) as usize;
        assert!(st[seq..].starts_with(&[0, 0, 2, 0, 0, 2, 0, 0, 3]));
    }
}

#[test]
fn adr0022_wide_reverse_chain_keeps_context_and_substitute() {
    let header = Buf::new()
        .u16(2)
        .u32(0)
        .u16(1)
        .u24(0)
        .u16(1)
        .u24(0)
        .u24(1)
        .u24(6)
        .done();
    let st = link(
        header,
        vec![
            (2, 4, coverage1(&[1])),
            (8, 3, coverage1(&[2])),
            (13, 3, coverage1(&[3])),
        ],
    );
    let data = font_with(vec![(
        b"GSUB",
        layout_table(&[(b"liga", &[0])], &[(8, st)]),
    )]);
    let out = subset(&Font::new(&data, 0).unwrap(), &chars("ABC")).unwrap();
    assert_eq!(num_glyphs(&out), 5);
    let table = out_table(&out, b"GSUB").unwrap();
    let sub = follow(follow(follow(&table, 8), 2), 6);
    assert_eq!(u16_at(sub, 0), 2);
    assert_eq!(&sub[16..22], &[0, 0, 1, 0, 0, 4]);
    for (at, glyph) in [(8, 2), (13, 3)] {
        let off = u32::from_be_bytes([0, sub[at], sub[at + 1], sub[at + 2]]) as usize;
        assert!(sub[off..].starts_with(&coverage1(&[glyph])));
    }
}

#[test]
fn adr0022_wide_ligature_keeps_components_and_result() {
    let lig = Buf::new().u24(6).u16(2).u24(2).done();
    let set = link(Buf::new().u16(1).u24(0).done(), vec![(2, 3, lig)]);
    let st = link(
        Buf::new().u16(2).u32(0).u24(1).u24(0).done(),
        vec![(2, 4, coverage1(&[1])), (9, 3, set)],
    );
    let data = font_with(vec![(
        b"GSUB",
        layout_table(&[(b"liga", &[0])], &[(4, st)]),
    )]);
    let out = subset(&Font::new(&data, 0).unwrap(), &chars("AB")).unwrap();
    assert_eq!(num_glyphs(&out), 4);
    let table = out_table(&out, b"GSUB").unwrap();
    let st = follow(follow(follow(&table, 8), 2), 6);
    let follow24 =
        |d: &[u8], at: usize| u32::from_be_bytes([0, d[at], d[at + 1], d[at + 2]]) as usize;
    let set = &st[follow24(st, 9)..];
    assert!(set[follow24(set, 2)..].starts_with(&[0, 0, 3, 0, 2, 0, 0, 2]));
}

#[test]
fn adr0022_wide_pair_classes_keep_advance() {
    let pair = link(
        Buf::new()
            .u16(4)
            .u32(0)
            .u16(4)
            .u16(0)
            .u32(0)
            .u32(0)
            .u16(2)
            .u16(2)
            .i16(0)
            .i16(0)
            .i16(0)
            .i16(-43)
            .done(),
        vec![
            (2, 4, coverage1(&[2])),
            (10, 4, class_def2(&[(2, 2, 1)])),
            (14, 4, class_def2(&[(3, 3, 1)])),
        ],
    );
    let data = font_with(vec![(
        b"GPOS",
        layout_table(&[(b"kern", &[0])], &[(2, pair)]),
    )]);
    let out = subset(&Font::new(&data, 0).unwrap(), &chars("BC")).unwrap();
    let table = out_table(&out, b"GPOS").unwrap();
    let list = follow(&table, 8);
    assert_eq!(u16_at(list, 0), 1);
    let st = follow(follow(list, 2), 6);
    assert_eq!(u16_at(st, 0), 4);
    assert_eq!(&st[18..26], &[0, 1, 0, 2, 0, 0, 255, 213]);
}

#[test]
fn adr0022_wide_pair_set_keeps_selected_second_glyph() {
    let records = Buf::new().u24(2).u24(2).i16(-21).u24(3).i16(-43).done();
    let pair = link(
        Buf::new().u16(3).u32(0).u16(4).u16(0).u24(1).u24(0).done(),
        vec![(2, 4, coverage1(&[1])), (13, 3, records)],
    );
    let data = font_with(vec![(
        b"GPOS",
        layout_table(&[(b"kern", &[0])], &[(2, pair)]),
    )]);
    let out = subset(&Font::new(&data, 0).unwrap(), &chars("AC")).unwrap();
    let table = out_table(&out, b"GPOS").unwrap();
    let list = follow(&table, 8);
    assert_eq!(u16_at(list, 0), 1);
    let st = follow(follow(list, 2), 6);
    assert_eq!(u16_at(st, 0), 3);
    let at = u32::from_be_bytes([0, st[13], st[14], st[15]]) as usize;
    assert!(st[at..].starts_with(&[0, 0, 1, 0, 0, 2, 255, 213]));
}

#[test]
fn adr0022_mark_anchors_survive_a_retained_wide_gid() {
    let anchor = Buf::new().u16(1).i16(-9).i16(47).done();
    for kind in [4, 5, 6] {
        let marks = link(
            Buf::new().u16(1).u16(0).u16(0).done(),
            vec![(4, 2, anchor.clone())],
        );
        let matrix = link(
            Buf::new().u16(1).u16(0).done(),
            vec![(2, 2, anchor.clone())],
        );
        let bases = if kind == 5 {
            link(Buf::new().u16(1).u16(0).done(), vec![(2, 2, matrix)])
        } else {
            matrix
        };
        let st = link(
            Buf::new().u16(1).u16(0).u16(0).u16(1).u16(0).u16(0).done(),
            vec![
                (2, 2, vec![0, 3, 0, 0, 1, 1, 0, 0]),
                (4, 2, coverage1(&[1])),
                (8, 2, marks),
                (10, 2, bases),
            ],
        );
        let mut tables = sample_tables();
        tables
            .iter_mut()
            .find(|(tag, _)| *tag == b"hmtx")
            .unwrap()
            .1
            .resize(2 * 65537 + 40, 0);
        tables.extend([
            (b"MAXP", vec![0, 0, 80, 0, 1, 0, 1]),
            (b"GPOS", layout_table(&[(b"mark", &[0])], &[(kind, st)])),
        ]);
        tables.sort_by_key(|(tag, _)| **tag);
        let data = sfnt(&tables);
        let input = chars("A")
            .map_set(SetKind::Glyphs, |set| {
                set.add(65536);
            })
            .with_flags(Flags::RETAIN_GIDS);
        let out = subset(&Font::new(&data, 0).unwrap(), &input).unwrap();
        let gpos = out_table(&out, b"GPOS").unwrap();
        let st = follow(follow(follow(&gpos, 8), 2), 6);
        assert!(follow(st, 2).starts_with(&[0, 3, 0, 0, 1, 1, 0, 0]));
        assert!(follow(follow(st, 8), 4).starts_with(&anchor));
        let base = follow(st, 10);
        let matrix = if kind == 5 { follow(base, 2) } else { base };
        assert!(follow(matrix, 2).starts_with(&anchor));
    }
}

#[test]
fn adr0022_layout12_uses_extended_header_and_retains_lookups() {
    let src = layout_table(&[(b"liga", &[0])], &[(1, single(&[1], 2))]);
    for wide in [false, true] {
        let mut table = vec![0; 26];
        table[..4].copy_from_slice(&0x0001_0002u32.to_be_bytes());
        table.extend_from_slice(&src[10..]);
        for i in 0..3 {
            let mut offset = usize::from(u16_at(&src, 4 + 2 * i)) + 16;
            if wide {
                if i == 2 {
                    let lookup = table[offset..].to_vec();
                    offset = table.len();
                    table.extend_from_slice(&[0, 1, 0, 0, 0, 6]);
                    table.extend_from_slice(&lookup[4..]);
                }
                table[14 + 4 * i..18 + 4 * i].copy_from_slice(&(offset as u32).to_be_bytes());
            } else {
                table[4 + 2 * i..6 + 2 * i].copy_from_slice(&(offset as u16).to_be_bytes());
            }
        }
        let data = font_with(vec![(b"GSUB", table)]);
        let out = subset(&Font::new(&data, 0).unwrap(), &chars("A")).unwrap();
        assert_eq!(num_glyphs(&out), 3);
        let result = out_table(&out, b"GSUB").unwrap();
        assert_eq!(&result[..14], &[0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let at = u32::from_be_bytes(result[22..26].try_into().unwrap()) as usize;
        assert_eq!(u16_at(&result, at), 1);
        let len = if wide { 4 } else { 2 };
        let expected = if wide { &[0, 0, 0, 6][..] } else { &[0, 4][..] };
        assert_eq!(&result[at + 2..at + 2 + len], expected);
    }
}

#[test]
fn adr0022_gdef14_class_offsets_match_harfbuzz() {
    for wide in [false, true] {
        let mut header = vec![0; 38];
        header[..4].copy_from_slice(&0x0001_0004u32.to_be_bytes());
        let (at, width) = if wide { (18, 4) } else { (4, 2) };
        let classes = class_def2(&[(1, 3, 1)]);
        let input = link(header, vec![(at, width, classes.clone())]);
        let data = font_with(vec![(b"GDEF", input.clone())]);
        let font = Font::new(&data, 0).unwrap();
        let out = subset(&font, &chars("ABC")).unwrap();
        let expected = if wide {
            input
        } else {
            gdef_with_classes(classes)
        };
        assert_eq!(out_table(&out, b"GDEF").unwrap(), expected);
    }
}

#[test]
fn adr0022_gdef14_ligature_carets_match_harfbuzz() {
    let mut header = vec![0; 38];
    header[..4].copy_from_slice(&0x0001_0004u32.to_be_bytes());
    let carets = vec![
        0, 0, 0, 10, 0, 0, 1, 0, 0, 16, // coverage, count, LigGlyph
        0, 1, 0, 1, 0, 1, // coverage contains glyph 1
        0, 1, 0, 4, 0, 1, 0, 100, // one format-1 caret at 100
    ];
    let input = link(header, vec![(26, 4, carets)]);
    let data = font_with(vec![(b"GDEF", input.clone())]);
    let font = Font::new(&data, 0).unwrap();
    let out = subset(&font, &chars("ABC")).unwrap();
    assert_eq!(out_table(&out, b"GDEF").unwrap(), input);
}

#[test]
fn adr0022_context_coverage_retains_high_glyph_and_nested_lookup() {
    let wide = vec![0, 3, 0, 0, 1, 1, 0, 0];
    let rule_context = |rule: Vec<u8>| {
        let rules = link(vec![0, 1, 0, 0], vec![(2, 2, rule)]);
        link(
            vec![0, 1, 0, 0, 0, 1, 0, 0],
            vec![(2, 2, wide.clone()), (6, 2, rules)],
        )
    };
    let class_context = |chained: bool, rule: Vec<u8>| {
        let classes = vec![0, 3, 1, 0, 0, 0, 0, 1, 0, 0, 1];
        let rules = link(vec![0, 1, 0, 0], vec![(2, 2, rule)]);
        if chained {
            link(
                vec![0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0],
                vec![
                    (2, 2, wide.clone()),
                    (4, 2, classes.clone()),
                    (6, 2, classes.clone()),
                    (8, 2, classes),
                    (14, 2, rules),
                ],
            )
        } else {
            link(
                vec![0, 2, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0],
                vec![(2, 2, wide.clone()), (4, 2, classes), (10, 2, rules)],
            )
        }
    };
    let wide_classes = vec![0, 3, 1, 0, 0, 0, 0, 1, 0, 0, 1];
    let class_rule = vec![0, 2, 0, 1, 0, 1, 0, 1, 0, 1];
    let wide_class_set = link(vec![0, 1, 0, 0, 0], vec![(2, 3, class_rule.clone())]);
    let wide_class_context = link(
        vec![0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0],
        vec![
            (2, 4, wide.clone()),
            (6, 4, wide_classes.clone()),
            (16, 3, wide_class_set),
        ],
    );
    let chain_class_rule = vec![0, 1, 0, 1, 0, 2, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1];
    let mut chain_header = vec![0; 26];
    chain_header[1] = 5;
    chain_header[19] = 2;
    let chain_class_context = link(
        chain_header,
        vec![
            (2, 4, wide.clone()),
            (6, 4, wide_classes.clone()),
            (10, 4, wide_classes.clone()),
            (14, 4, wide_classes),
            (
                23,
                3,
                link(vec![0, 1, 0, 0, 0], vec![(2, 3, chain_class_rule.clone())]),
            ),
        ],
    );
    let wide_rule = vec![0, 2, 0, 1, 1, 0, 0, 0, 1, 0, 1];
    let wide_set = link(vec![0, 1, 0, 0], vec![(2, 2, wide_rule)]);
    let wide_context = link(
        vec![0, 4, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0],
        vec![(2, 4, wide.clone()), (9, 3, wide_set)],
    );
    for (kind, st, at) in [
        (6, chain_class_context, 2),
        (5, wide_class_context, 2),
        (5, wide_context, 2),
        (
            6,
            link(
                vec![0, 4, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0],
                vec![
                    (2, 4, wide.clone()),
                    (
                        9,
                        3,
                        link(
                            vec![0, 1, 0, 0, 0],
                            vec![(
                                2,
                                3,
                                vec![
                                    0, 1, 1, 0, 0, 0, 2, 1, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 1, 0, 1,
                                ],
                            )],
                        ),
                    ),
                ],
            ),
            2,
        ),
        (
            5,
            link(
                vec![0, 6, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 1],
                vec![(6, 3, wide.clone())],
            ),
            6,
        ),
        (
            6,
            link(
                vec![0, 6, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1],
                vec![(6, 3, wide.clone())],
            ),
            6,
        ),
        (5, class_context(false, vec![0, 1, 0, 1, 0, 0, 0, 1]), 2),
        (
            6,
            class_context(true, vec![0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1]),
            2,
        ),
        (5, rule_context(vec![0, 1, 0, 1, 0, 0, 0, 1]), 2),
        (6, rule_context(vec![0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1]), 2),
        (
            5,
            link(
                Buf::new().u16(3).u16(1).u16(1).u16(0).u16(0).u16(1).done(),
                vec![(6, 2, wide.clone())],
            ),
            6,
        ),
        (
            6,
            link(
                Buf::new()
                    .u16(3)
                    .u16(0)
                    .u16(1)
                    .u16(0)
                    .u16(0)
                    .u16(1)
                    .u16(0)
                    .u16(1)
                    .done(),
                vec![(6, 2, wide.clone())],
            ),
            6,
        ),
    ] {
        let nested = vec![0, 3, 0, 0, 0, 9, 255, 0, 1, 0, 3, 0, 0, 1, 1, 0, 0];
        let mut tables = sample_tables();
        tables
            .iter_mut()
            .find(|(tag, _)| *tag == b"hmtx")
            .unwrap()
            .1
            .resize(2 * 65537 + 40, 0);
        tables.extend([
            (b"MAXP", vec![0, 0, 80, 0, 1, 0, 1]),
            (
                b"GSUB",
                layout_table(&[(b"liga", &[0])], &[(kind, st), (1, nested)]),
            ),
        ]);
        tables.sort_by_key(|(tag, _)| **tag);
        let data = sfnt(&tables);
        let input = Input::new()
            .map_set(SetKind::Glyphs, |set| {
                set.add(65536);
            })
            .with_flags(Flags::RETAIN_GIDS);
        let out = subset(&Font::new(&data, 0).unwrap(), &input).unwrap();
        let table = out_table(&out, b"GSUB").unwrap();
        let list = follow(&table, 8);
        assert_eq!(u16_at(list, 0), 2);
        let context = follow(follow(list, 2), 6);
        if u16_at(context, 0) == 5 {
            let cov = u32::from_be_bytes(context[2..6].try_into().unwrap()) as usize;
            assert!(context[cov..].starts_with(&wide));
            let index = if kind == 5 { 16 } else { 23 };
            let set =
                u32::from_be_bytes([0, context[index], context[index + 1], context[index + 2]])
                    as usize;
            let rule = u32::from_be_bytes([0, context[set + 2], context[set + 3], context[set + 4]])
                as usize;
            assert!(context[set + rule..].starts_with(if kind == 5 {
                &class_rule
            } else {
                &chain_class_rule
            }));
            continue;
        }
        if u16_at(context, 0) == 4 {
            let cov = u32::from_be_bytes(context[2..6].try_into().unwrap()) as usize;
            assert!(context[cov..].starts_with(&wide));
            let set = u32::from_be_bytes([0, context[9], context[10], context[11]]) as usize;
            if kind == 5 {
                assert!(follow(&context[set..], 2).starts_with(&[0, 2, 0, 1, 1, 0, 0, 0, 1, 0, 1]));
            } else {
                let rule =
                    u32::from_be_bytes([0, context[set + 2], context[set + 3], context[set + 4]])
                        as usize;
                assert!(context[set + rule..].starts_with(&[
                    0, 1, 1, 0, 0, 0, 2, 1, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 1, 0, 1
                ]));
            }
            continue;
        }
        if u16_at(context, 0) == 6 {
            let offset =
                u32::from_be_bytes([0, context[at], context[at + 1], context[at + 2]]) as usize;
            assert!(context[offset..].starts_with(&wide));
            assert_eq!(u16_at(context, if kind == 5 { 11 } else { 15 }), 1);
            continue;
        }
        assert!(follow(context, at).starts_with(&wide));
        if at == 2 {
            let set_at = match (u16_at(context, 0), kind) {
                (2, 5) => 10,
                (2, 6) => 14,
                _ => 6,
            };
            let rule = follow(follow(context, set_at), 2);
            assert_eq!(u16_at(rule, if kind == 5 { 6 } else { 10 }), 1);
        } else {
            assert_eq!(u16_at(context, if kind == 5 { 10 } else { 14 }), 1);
        }
    }
}

#[test]
fn adr0022_layout_12_writes_wide_lists_from_both_header_forms() {
    for (tag, feature, subtable) in [
        (b"GSUB", b"liga", vec![0, 1, 0, 6, 0, 1, 0, 1, 0, 1, 0, 1]),
        (
            b"GPOS",
            b"kern",
            vec![0, 1, 0, 8, 0, 4, 255, 213, 0, 1, 0, 1, 0, 1],
        ),
    ] {
        let narrow = layout_table(&[(feature, &[0])], &[(1, subtable)]);
        for wide in [false, true] {
            let mut table = vec![0; 26];
            table[..4].copy_from_slice(&0x10002u32.to_be_bytes());
            for (short, long) in [(4, 14), (6, 18), (8, 22)] {
                let offset = table.len();
                let list = follow(&narrow, short);
                if wide {
                    table[long..long + 4].copy_from_slice(&(offset as u32).to_be_bytes());
                } else {
                    table[short..short + 2].copy_from_slice(&(offset as u16).to_be_bytes());
                }
                if wide && short == 8 {
                    table.extend([0, 1, 0, 0, 0, 6]);
                    table.extend(follow(list, 2));
                } else {
                    table.extend(list);
                }
            }
            let data = font_with(vec![(tag, table)]);
            let out = subset(&Font::new(&data, 0).unwrap(), &chars("AB")).unwrap();
            let out = out_table(&out, tag).unwrap();
            assert_eq!(&out[..14], &[0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            let far = |d: &[u8], at| u32::from_be_bytes(d[at..at + 4].try_into().unwrap()) as usize;
            for at in [14, 18, 22] {
                assert_eq!(u16_at(&out, far(&out, at)), 1);
            }
            let list = &out[far(&out, 22)..];
            let lookup = if wide {
                &list[far(list, 2)..]
            } else {
                follow(list, 2)
            };
            assert_eq!(u16_at(lookup, 0), 1);
            if tag == b"GPOS" {
                let position = follow(lookup, 6);
                assert_eq!(u16_at(position, 4), 4);
                assert_eq!(u16_at(position, 6).cast_signed(), -43);
            }
        }
    }
}

#[test]
fn adr0022_wide_mark_positioning_keeps_marks_and_anchors() {
    let anchor = Buf::new().u16(1).i16(-9).i16(47).done();
    for kind in [4, 5, 6] {
        let marks = link(vec![0, 0, 1, 0, 0, 0, 0, 0], vec![(5, 3, anchor.clone())]);
        let matrix = link(vec![0, 0, 1, 0, 0, 0], vec![(3, 3, anchor.clone())]);
        let bases = if kind == 5 {
            link(vec![0, 0, 1, 0, 0, 0], vec![(3, 3, matrix)])
        } else {
            matrix
        };
        let mut header = vec![0; 20];
        header[1] = 2;
        header[11] = 1;
        let subtable = link(
            header,
            vec![
                (2, 4, coverage1(&[1])),
                (6, 4, coverage1(&[2])),
                (12, 4, marks),
                (16, 4, bases),
            ],
        );
        let data = font_with(vec![(
            b"GPOS",
            layout_table(&[(b"mark", &[0])], &[(kind, subtable)]),
        )]);
        let out = subset(&Font::new(&data, 0).unwrap(), &chars("AB")).unwrap();
        let gpos = out_table(&out, b"GPOS").unwrap();
        let list = follow(&gpos, 8);
        assert_eq!(u16_at(list, 0), 1, "missing format-2 mark lookup {kind}");
        let st = follow(follow(list, 2), 6);
        assert_eq!(u16_at(st, 0), 2);
        let far = |d: &[u8], at, width| {
            d[at..at + width]
                .iter()
                .fold(0usize, |v, &b| v * 256 + usize::from(b))
        };
        let marks = &st[far(st, 12, 4)..];
        assert!(marks[far(marks, 5, 3)..].starts_with(&anchor));
        let base = &st[far(st, 16, 4)..];
        let matrix = if kind == 5 {
            &base[far(base, 3, 3)..]
        } else {
            base
        };
        assert!(matrix[far(matrix, 3, 3)..].starts_with(&anchor));
    }
}

fn copied_gsub_condition_font() -> Vec<u8> {
    let gsub = gsub_with_feature_condition(Buf::new().u16(2).i16(-7).u32(2).done());
    font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[])),
        (b"GSUB", gsub),
    ])
}

fn copied_gpos_condition_font() -> Vec<u8> {
    let template = gsub_with_feature_condition(Buf::new().u16(2).i16(-7).u32(2).done());
    let fv_at = u32::from_be_bytes(template[10..14].try_into().unwrap()) as usize;
    let position = vec![0, 1, 0, 8, 0, 4, 0, 12, 0, 1, 0, 1, 0, 1];
    let mut gpos = gsubgpos(
        0x10001,
        script_list(vec![(b"DFLT", script(lang_sys(0xffff, &[0]), vec![]))]),
        feature_list(&[(b"kern", &[0])]),
        lookup_list(
            vec![
                lookup(1, 0, vec![position.clone()], None),
                lookup(1, 0, vec![position], None),
            ],
            false,
        ),
    );
    let offset = gpos.len() as u32;
    gpos[10..14].copy_from_slice(&offset.to_be_bytes());
    gpos.extend(&template[fv_at..]);
    font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[])),
        (b"GPOS", gpos),
    ])
}

fn copied_math_font() -> Vec<u8> {
    let device = Buf::new().u16(0).u16(2).u16(0x8000).done();
    let constants = link(vec![0; 214], vec![(10, 2, device)]);
    let math = link(
        Buf::new().u32(0x0001_0000).u16(0).u16(0).u16(0).done(),
        vec![(4, 2, constants)],
    );
    font_with(vec![
        (b"GDEF", gdef_with_referenced_store(&[0])),
        (b"MATH", math),
    ])
}

#[test]
fn copied_gdef_reference_inputs_for_harfbuzz() {
    fixture_input::export(
        "gdef-copied-gsub-condition-hb15.otf",
        &copied_gsub_condition_font(),
    )
    .unwrap();
    fixture_input::export("gdef-copied-math-hb15.otf", &copied_math_font()).unwrap();
    fixture_input::export(
        "gdef-copied-gpos-condition-hb15.otf",
        &copied_gpos_condition_font(),
    )
    .unwrap();
}

#[test]
fn copied_gsub_condition_matches_harfbuzz() {
    let bytes = copied_gsub_condition_font();
    let input = chars("ABC").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"GSUB").to_u32());
    });
    let actual = subset(&Font::new(&bytes, 0).unwrap(), &input).unwrap();
    assert_eq!(
        actual,
        include_bytes!("data/gdef-copied-gsub-condition-hb15.otf")
    );
}

#[test]
fn copied_math_matches_harfbuzz() {
    let bytes = copied_math_font();
    let input = chars("A").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"MATH").to_u32());
    });
    let actual = subset(&Font::new(&bytes, 0).unwrap(), &input).unwrap();
    assert_eq!(actual, include_bytes!("data/gdef-copied-math-hb15.otf"));
}

#[test]
fn copied_gpos_condition_matches_harfbuzz() {
    let bytes = copied_gpos_condition_font();
    let input = chars("ABC").map_set(SetKind::NoSubsetTables, |set| {
        set.add(Tag::new(b"GPOS").to_u32());
    });
    let actual = subset(&Font::new(&bytes, 0).unwrap(), &input).unwrap();
    assert_eq!(
        actual,
        include_bytes!("data/gdef-copied-gpos-condition-hb15.otf")
    );
}

#[test]
fn adr0257_i1_i3_context_views_parity_and_short_circuit() {
    // Exercise Context formats 1..3 and ChainContext formats 1..3,
    // including 0 rules, 1 rule, short-circuit mismatch, and mutual/self cycles.
    let single_bc = link(
        Buf::new().u16(2).u16(0).u16(1).u16(g('C')).done(),
        vec![(2, 2, coverage1(&[g('B')]))],
    );
    let single_de = link(
        Buf::new().u16(2).u16(0).u16(1).u16(g('E')).done(),
        vec![(2, 2, coverage1(&[g('D')]))],
    );
    // ContextFormat1: glyph 1 ('A'), 2 inputs ('A', 'B'), triggers SingleSubst(B->C) at seq=1.
    let rule_f1 = Buf::new()
        .u16(2)
        .u16(1)
        .u16(g('B'))
        .u16(1)
        .u16(0)
        .done();
    let rset_f1 = link(Buf::new().u16(1).u16(0).done(), vec![(2, 2, rule_f1)]);
    let ctx_f1 = link(
        Buf::new().u16(1).u16(0).u16(1).u16(0).done(),
        vec![(2, 2, coverage1(&[g('A')])), (6, 2, rset_f1)],
    );
    // ChainContextFormat2 with ClassDef: triggers SingleSubst(D->E) only when lookahead has class 1 ('C')
    // and backtrack has class 2 ('A'). Also includes a cyclic self-reference to verify termination.
    let class_bt = Buf::new().u16(1).u16(g('A')).u16(1).u16(2).done();
    let class_in = Buf::new().u16(1).u16(g('D')).u16(1).u16(1).done();
    let class_la = Buf::new().u16(1).u16(g('C')).u16(1).u16(1).done();
    let cr_match = Buf::new()
        .u16(1)
        .u16(2) // backtrack class 2 ('A')
        .u16(1) // inputCount
        .u16(1)
        .u16(1) // lookahead class 1 ('C')
        .u16(2) // 2 records: self-cycle (lookup 2) + lookup 1 (D->E)
        .u16(0)
        .u16(2)
        .u16(0)
        .u16(1)
        .done();
    let cr_miss = Buf::new()
        .u16(1)
        .u16(99) // nonexistent backtrack class -> short-circuits
        .u16(1)
        .u16(1)
        .u16(1)
        .u16(1)
        .u16(0)
        .u16(1)
        .done();
    let crset = link(
        Buf::new().u16(2).u16(0).u16(0).done(),
        vec![(2, 2, cr_miss), (4, 2, cr_match)],
    );
    let chain_f2 = link(
        Buf::new()
            .u16(2)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(2)
            .u16(0)
            .u16(0)
            .done(),
        vec![
            (2, 2, coverage1(&[g('D')])),
            (4, 2, class_bt),
            (6, 2, class_in),
            (8, 2, class_la),
            (14, 2, crset),
        ],
    );
    // ContextFormat3 with 1 coverage ('E') and empty ruleset coverage test
    let ctx_f3 = link(
        Buf::new().u16(3).u16(1).u16(1).u16(0).u16(0).u16(0).done(),
        vec![(6, 2, coverage1(&[g('E')]))],
    );
    // ChainContextFormat3 with backtrack=['C'], input=['E'], lookahead=['Z'] (not retained -> short circuit)
    let chain_f3 = link(
        Buf::new()
            .u16(3)
            .u16(1)
            .u16(0)
            .u16(1)
            .u16(0)
            .u16(1)
            .u16(0)
            .u16(1)
            .u16(0)
            .u16(3)
            .done(),
        vec![
            (4, 2, coverage1(&[g('C')])),
            (8, 2, coverage1(&[g('E')])),
            (12, 2, coverage1(&[g('Z')])),
        ],
    );
    let gsub = layout_table(
        &[(b"liga", &[0, 2, 4, 5])],
        &[
            (1, single_bc), // 0
            (1, single_de), // 1
            (6, chain_f2),  // 2
            (5, ctx_f1),    // 3
            (5, ctx_f3),    // 4
            (6, chain_f3),  // 5
        ],
    );
    let mut tables = sample_tables();
    tables.push((b"GSUB", gsub));
    tables.sort_by_key(|(t, _)| **t);
    let data = sfnt(&tables);
    let font = Font::new(&data, 0).unwrap();

    // Keeping A, B, D: Context/ChainContext activates C (via A+B) and E (via A+D+C), not Z.
    let inp = chars("ABD");
    let plain = sofel_subset::Plan::new(&font, &inp).unwrap();
    let prep = sofel_subset::Prepared::new(&font);
    let fast = sofel_subset::Plan::with_prepared(&font, &prep, &inp).unwrap();
    assert_eq!(plain.new_to_old_glyphs(), fast.new_to_old_glyphs());
    assert_eq!(plain.execute(&font).unwrap(), fast.execute(&font).unwrap());
    let kept: Vec<u32> = plain.glyph_set().iter().collect();
    assert!(kept.contains(&u32::from(g('C'))));
    assert!(kept.contains(&u32::from(g('E'))));
    assert!(!kept.contains(&u32::from(g('Z'))));
}
