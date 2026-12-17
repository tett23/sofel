//! Root ADR 0237: HarfBuzz-compatible binary search (`hb_bsearch_impl`)
//! for `cmap` format 4, 12 and 13 lookups in `sofel-font`, keeping
//! `sofel_read::cmap::Subtable::glyph` and FreeType lookups unchanged.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::{
    Buf, HeadSpec, Seg, Uvs, cmap, cmap0, cmap4, cmap6, cmap10, cmap12_13, cmap14_15, head, hhea,
    hmtx, maxp05, seg, seg_ids, sfnt,
};
use sofel_font::Font;
use sofel_font::read::cmap::Cmap;
use sofel_font::read::{GlyphId, Tag};

const NUM_GLYPHS: u16 = 64;

fn build_font(cmap_bytes: Vec<u8>) -> Vec<u8> {
    build_font_with_records(&[(b"cmap", cmap_bytes)])
}

fn build_font_with_records(extra: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let long: Vec<(u16, i16)> = (0..NUM_GLYPHS).map(|g| (600 + g, 10)).collect();
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(NUM_GLYPHS)),
        (b"hmtx", hmtx(&long, &[])),
        (b"maxp", maxp05(NUM_GLYPHS)),
    ];
    tables.extend_from_slice(extra);
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

fn fuzz_font(input: &[u8]) -> &[u8] {
    let n = usize::from(u16::from_be_bytes([input[0], input[1]]));
    let rest = &input[3..];
    &rest[..n.min(rest.len())]
}

/// Reference HarfBuzz `hb_bsearch_impl` over closed `[0..=len - 1]`.
fn hb_bsearch<F>(len: usize, mut cmp: F) -> Option<usize>
where
    F: FnMut(usize) -> i32,
{
    let mut min: i32 = 0;
    let mut max: i32 = len as i32 - 1;
    while min <= max {
        let mid = ((min as u32 + max as u32) / 2) as usize;
        let c = cmp(mid);
        if c < 0 {
            max = mid as i32 - 1;
        } else if c > 0 {
            min = mid as i32 + 1;
        } else {
            return Some(mid);
        }
    }
    None
}

/// Reference `CmapSubtableFormat4::accelerator_t::get_glyph` segment search.
fn hb_find_format4(segs: &[(u16, u16)], cp: u32) -> Option<usize> {
    hb_bsearch(segs.len(), |i| {
        let (start, end) = segs[i];
        if cp > u32::from(end) {
            1
        } else if cp < u32::from(start) {
            -1
        } else {
            0
        }
    })
}

/// Reference pre-ADR `Format4::find` (FreeType's half-open midpoint search).
fn ft_find_format4(segs: &[(u16, u16)], cp: u32) -> Option<usize> {
    let (mut min, mut max) = (0usize, segs.len());
    while min < max {
        let mid = min.midpoint(max);
        let (start, end) = segs[mid];
        if cp < u32::from(start) {
            max = mid;
        } else if cp > u32::from(end) {
            min = mid + 1;
        } else {
            return Some(mid);
        }
    }
    None
}

/// Reference `CmapSubtableLongGroup::cmp` with `hb_bsearch_impl`.
fn hb_find_groups(groups: &[(u32, u32)], cp: u32) -> Option<usize> {
    hb_bsearch(groups.len(), |i| {
        let (start, end) = groups[i];
        if cp < start {
            -1
        } else if cp > end {
            1
        } else {
            0
        }
    })
}

/// Reference pre-ADR `search_group` (half-open midpoint search).
fn ft_find_groups(groups: &[(u32, u32)], cp: u32) -> Option<usize> {
    let (mut min, mut max) = (0usize, groups.len());
    while min < max {
        let mid = min.midpoint(max);
        let (start, end) = groups[mid];
        if cp < start {
            max = mid;
        } else if cp > end {
            min = mid + 1;
        } else {
            return Some(mid);
        }
    }
    None
}

fn subtable_of(font_bytes: &[u8]) -> sofel_font::read::cmap::Subtable<'_> {
    let font = Font::new(font_bytes, 0).unwrap();
    let cmap = Cmap::new(font.table(Tag::new(b"cmap")).unwrap()).unwrap();
    cmap.record(0).unwrap().subtable().unwrap()
}

fn delta_for(cp: u16, gid: u16) -> i16 {
    gid.wrapping_sub(cp) as i16
}

fn raw_format4(segs: &[(u16, u16, i16, u16)], tail: &[u16]) -> Vec<u8> {
    let n = segs.len();
    let length = 16 + 8 * n + 2 * tail.len();
    let mut b = Buf::new()
        .u16(4)
        .u16(length as u16)
        .u16(0)
        .u16((n * 2) as u16)
        .u16(2)
        .u16(0)
        .u16(0);
    for &(_, end, _, _) in segs {
        b = b.u16(end);
    }
    b = b.u16(0);
    for &(start, _, _, _) in segs {
        b = b.u16(start);
    }
    for &(_, _, delta, _) in segs {
        b = b.i16(delta);
    }
    for &(_, _, _, ro) in segs {
        b = b.u16(ro);
    }
    for &g in tail {
        b = b.u16(g);
    }
    b.done()
}

#[test]
fn adr0237_i1_i3_cmap_format4_hb_bsearch_on_overlap() {
    // Format 4 with segCount = 2, 3, 4 overlapping segments.
    let f4_cases: Vec<(&str, Vec<Seg>, u32, bool)> = vec![
        (
            "segCount=2 overlap",
            vec![
                seg(0x41, 0x42, delta_for(0x41, 10)),
                seg(0x41, 0xFFFF, delta_for(0x41, 20)),
            ],
            0x41,
            true,
        ),
        (
            "segCount=3 overlap unsorted",
            vec![
                seg(0x40, 0x45, delta_for(0x40, 10)),
                seg(0x60, 0x65, delta_for(0x60, 30)),
                seg(0x40, 0xFFFF, delta_for(0x40, 20)),
            ],
            0x41,
            false,
        ),
        (
            "segCount=3 all overlap",
            vec![
                seg(0x40, 0x45, delta_for(0x40, 10)),
                seg(0x40, 0x45, delta_for(0x40, 20)),
                seg(0x40, 0xFFFF, delta_for(0x40, 30)),
            ],
            0x41,
            true,
        ),
        (
            "segCount=4 overlap",
            vec![
                seg(0x40, 0x45, delta_for(0x40, 10)),
                seg(0x40, 0x45, delta_for(0x40, 20)),
                seg(0x40, 0x45, delta_for(0x40, 30)),
                seg(0x40, 0xFFFF, delta_for(0x40, 40)),
            ],
            0x41,
            true,
        ),
    ];

    for (label, segs, cp, ft_accepts) in f4_cases {
        let bounds: Vec<(u16, u16)> = segs.iter().map(|s| (s.start, s.end)).collect();
        let hb_idx = hb_find_format4(&bounds, cp).unwrap();
        let ft_idx = ft_find_format4(&bounds, cp).unwrap();
        let want_hb = GlyphId(u32::from(
            (cp as u16).wrapping_add(segs[hb_idx].delta as u16),
        ));
        let want_ft = GlyphId(u32::from(
            (cp as u16).wrapping_add(segs[ft_idx].delta as u16),
        ));

        let data = build_font(cmap(&[(3, 1, cmap4(&segs))]));
        let font = Font::new(&data, 0).unwrap();
        let sub = subtable_of(&data);

        assert_eq!(font.nominal_glyph_raw(cp), Some(want_hb), "{label} raw");
        assert_eq!(font.nominal_glyph(cp), Some(want_hb), "{label} nominal");
        assert_eq!(
            sub.glyph_hb(cp),
            Some(want_hb),
            "{label} Subtable::glyph_hb"
        );
        assert_eq!(sub.glyph(cp), Some(want_ft), "{label} Subtable::glyph");
        if ft_accepts {
            assert_eq!(
                font.ft_charmap_glyph(0, cp).unwrap(),
                Some(want_ft),
                "{label} ft_charmap_glyph"
            );
        } else {
            assert!(
                font.ft_charmap_glyph(0, cp).is_err(),
                "{label} ft_charmap_glyph expected InvalidCharmap"
            );
        }
    }

    // Inverted segment (start > end) at mid = 1 (segCount = 3): HarfBuzz checks
    // endCode first (0x41 > 0x30 -> moves right to index 2), while FreeType
    // checks startCode first (0x41 < 0x50 -> moves left to index 0 and misses
    // index 2).
    let inverted = build_font(cmap(&[(
        3,
        1,
        cmap4(&[
            seg(0x20, 0x25, delta_for(0x20, 5)),
            seg(0x50, 0x30, delta_for(0x30, 10)),
            seg(0x40, 0x45, delta_for(0x40, 20)),
        ]),
    )]));
    let font = Font::new(&inverted, 0).unwrap();
    let sub = subtable_of(&inverted);
    assert_eq!(font.nominal_glyph_raw(0x41), Some(GlyphId(21)));
    assert_eq!(font.nominal_glyph(0x41), Some(GlyphId(21)));
    assert_eq!(sub.glyph_hb(0x41), Some(GlyphId(21)));
    assert_eq!(sub.glyph(0x41), None);
    assert!(font.ft_charmap_glyph(0, 0x41).is_err());

    // Format 4 idRangeOffset semantics:
    // - Overlapping seg[0] uses idRangeOffset (including odd offset 5 -> 5/2 = 2
    //   into glyphIdArray after 2 segments: 2 + 0 + 0 - 2 = 0 -> tail[0] = 33).
    // - Small idRangeOffset = 2 at i = 0, segCount = 2: HarfBuzz computes
    //   1 + 0 + 0 - 2 (underflow >= glyphIdArrayLength) -> None, whereas
    //   FreeType reads idRangeOffset[1].
    let odd_ro = build_font(cmap(&[(
        3,
        1,
        raw_format4(&[(0x41, 0x41, 0, 5), (0x41, 0xFFFF, 1, 0)], &[33]),
    )]));
    let font = Font::new(&odd_ro, 0).unwrap();
    let sub = subtable_of(&odd_ro);
    assert_eq!(font.nominal_glyph_raw(0x41), Some(GlyphId(33)));
    assert_eq!(font.nominal_glyph(0x41), Some(GlyphId(33)));
    assert_eq!(sub.glyph_hb(0x41), Some(GlyphId(33)));
    assert_eq!(sub.glyph(0x41), Some(GlyphId(66)));

    let underflow_ro = build_font(cmap(&[(
        3,
        1,
        raw_format4(&[(0x41, 0x41, 0, 2), (0x41, 0xFFFF, 1, 0)], &[33]),
    )]));
    let font = Font::new(&underflow_ro, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x41), None);
    assert_eq!(font.nominal_glyph(0x41), None);
    assert_eq!(subtable_of(&underflow_ro).glyph_hb(0x41), None);

    // Final 0xFFFF segment with idRangeOffset = 0xFFFF or out-of-bounds offset.
    let ffff_ro = build_font(cmap(&[(
        3,
        1,
        raw_format4(&[(0x41, 0x41, 1, 0), (0xFFFF, 0xFFFF, 0, 0xFFFF)], &[]),
    )]));
    let font = Font::new(&ffff_ro, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0xFFFF), None);
    assert_eq!(subtable_of(&ffff_ro).glyph_hb(0xFFFF), None);
    assert_eq!(subtable_of(&ffff_ro).glyph(0xFFFF), None);

    // Final 0xFFFF segment with in-bounds idRangeOffset, plus glyphIdArray
    // entry 0 (short-circuited before delta) and delta wrapping to 0.
    let f4_zero_cases = build_font(cmap(&[(
        3,
        1,
        cmap4(&[
            seg_ids(0x41, 0x42, 5, vec![0, 65531]),
            seg_ids(0xFFFF, 0xFFFF, 0, vec![7]),
        ]),
    )]));
    let font = Font::new(&f4_zero_cases, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x41), None);
    assert_eq!(font.nominal_glyph_raw(0x42), None);
    assert_eq!(font.nominal_glyph_raw(0xFFFF), Some(GlyphId(7)));
    assert_eq!(font.nominal_glyph_raw(0x10041), None);

    // Empty Format 4 (segCount == 0).
    let empty_f4 = build_font(cmap(&[(3, 1, cmap4(&[]))]));
    let font = Font::new(&empty_f4, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x41), None);

    // Format 12 and 13 with glyphID == 0.
    let f12_zero = build_font(cmap(&[(3, 10, cmap12_13(12, &[(0x41, 0x42, 0)]))]));
    let font = Font::new(&f12_zero, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x41), None);
    assert_eq!(font.nominal_glyph_raw(0x42), Some(GlyphId(1)));
    let f13_zero = build_font(cmap(&[(3, 10, cmap12_13(13, &[(0x41, 0x42, 0)]))]));
    let font = Font::new(&f13_zero, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x41), None);
    assert_eq!(font.nominal_glyph_raw(0x42), None);

    // UVS Default fallback and symbol (3, 0) remap share Font::lookup.
    let uvs_and_f4 = cmap(&[
        (
            0,
            5,
            cmap14_15(
                false,
                &[Uvs {
                    selector: 0xFE00,
                    defaults: Some(vec![(0x41, 0)]),
                    mappings: Some(vec![(0x42, 7)]),
                }],
            ),
        ),
        (
            3,
            0,
            cmap4(&[
                seg(0xF041, 0xF041, delta_for(0xF041, 15)),
                seg(0xF041, 0xFFFF, delta_for(0xF041, 25)),
            ]),
        ),
    ]);
    let sym = build_font(uvs_and_f4);
    let font = Font::new(&sym, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x41), Some(GlyphId(15)));
    assert_eq!(font.nominal_glyph(0x41), Some(GlyphId(15)));
    assert_eq!(font.variation_glyph_raw(0x41, 0xFE00), Some(GlyphId(15)));
    assert_eq!(font.variation_glyph(0x41, 0xFE00), Some(GlyphId(15)));

    // Format 12 and 13 with group counts 2, 3, 4 overlapping groups.
    for fmt in [12u16, 13] {
        let g_cases: Vec<(&str, Vec<(u32, u32, u32)>, u32)> = vec![
            ("n=2", vec![(0x41, 0x45, 10), (0x41, 0xFFFF, 20)], 0x41),
            (
                "n=3 unsorted",
                vec![(0x40, 0x45, 10), (0x60, 0x65, 30), (0x40, 0xFFFF, 20)],
                0x41,
            ),
            (
                "n=4",
                vec![
                    (0x40, 0x45, 10),
                    (0x40, 0x45, 20),
                    (0x40, 0x45, 30),
                    (0x40, 0xFFFF, 40),
                ],
                0x41,
            ),
        ];
        for (label, groups, cp) in g_cases {
            let bounds: Vec<(u32, u32)> = groups.iter().map(|&(s, e, _)| (s, e)).collect();
            let hb_idx = hb_find_groups(&bounds, cp).unwrap();
            let ft_idx = ft_find_groups(&bounds, cp).unwrap();
            let glyph_for = |idx: usize| {
                let (s, _, g) = groups[idx];
                GlyphId(if fmt == 12 { g + (cp - s) } else { g })
            };
            let want_hb = glyph_for(hb_idx);
            let want_ft = glyph_for(ft_idx);

            let data = build_font(cmap(&[(3, 10, cmap12_13(fmt, &groups))]));
            let font = Font::new(&data, 0).unwrap();
            let sub = subtable_of(&data);

            assert_eq!(
                font.nominal_glyph_raw(cp),
                Some(want_hb),
                "fmt {fmt} {label} raw"
            );
            assert_eq!(
                font.nominal_glyph(cp),
                Some(want_hb),
                "fmt {fmt} {label} nominal"
            );
            assert_eq!(
                sub.glyph_hb(cp),
                Some(want_hb),
                "fmt {fmt} {label} Subtable::glyph_hb"
            );
            assert_eq!(
                sub.glyph(cp),
                Some(want_ft),
                "fmt {fmt} {label} Subtable::glyph"
            );
            assert!(
                font.ft_charmap_glyph(0, cp).is_err(),
                "fmt {fmt} {label} ft_charmap_glyph expected InvalidCharmap"
            );
        }
    }
}

#[test]
fn adr0237_i1_fuzz_inputs_match_harfbuzz_glyph() {
    let crash_8ddab66b = include_bytes!("fuzz-inputs/adr0237-fuzz-cmap4-overlap-8ddab66b.bin");
    let font_bytes = fuzz_font(crash_8ddab66b);
    let font = Font::new(font_bytes, 0).unwrap();
    // numGlyphs is 3, so nominal_glyph drops gid 257 while nominal_glyph_raw returns it.
    assert_eq!(font.nominal_glyph_raw(u32::from(b'A')), Some(GlyphId(257)));
    assert_eq!(font.nominal_glyph(u32::from(b'A')), None);
    assert_eq!(
        subtable_of(font_bytes).glyph(u32::from(b'A')),
        Some(GlyphId(66))
    );

    let crash_8324cd06 = include_bytes!("fuzz-inputs/adr0237-fuzz-cmap4-overlap-8324cd06.bin");
    let font_bytes = fuzz_font(crash_8324cd06);
    let font = Font::new(font_bytes, 0).unwrap();
    // numGlyphs is 5, so nominal_glyph drops gid 65 while nominal_glyph_raw returns it.
    assert_eq!(font.nominal_glyph_raw(u32::from(b'A')), Some(GlyphId(65)));
    assert_eq!(font.nominal_glyph(u32::from(b'A')), None);
    assert_eq!(
        subtable_of(font_bytes).glyph(u32::from(b'A')),
        Some(GlyphId(66))
    );
}

#[test]
fn adr0237_i2_sorted_disjoint_cmap_unchanged() {
    // Format 4 with 1..=5 sorted disjoint segments (both delta and glyphIdArray).
    let f4_tables: Vec<Vec<Seg>> = vec![
        vec![seg(0xFFFF, 0xFFFF, 1)],
        vec![seg(0x41, 0x43, delta_for(0x41, 1)), seg(0xFFFF, 0xFFFF, 1)],
        vec![
            seg(0x20, 0x20, delta_for(0x20, 1)),
            seg_ids(0x41, 0x43, 2, vec![3, 0, 5]),
            seg(0xFFFF, 0xFFFF, 1),
        ],
        vec![
            seg(0x20, 0x22, delta_for(0x20, 1)),
            seg(0x30, 0x32, delta_for(0x30, 4)),
            seg_ids(0x41, 0x42, 0, vec![10, 11]),
            seg(0xFFFF, 0xFFFF, 1),
        ],
        vec![
            seg(0x20, 0x20, delta_for(0x20, 1)),
            seg(0x30, 0x31, delta_for(0x30, 2)),
            seg(0x41, 0x42, delta_for(0x41, 4)),
            seg_ids(0x61, 0x62, 1, vec![8, 9]),
            seg(0xFFFF, 0xFFFF, 1),
        ],
    ];
    for segs in f4_tables {
        let data = build_font(cmap(&[(3, 1, cmap4(&segs))]));
        let font = Font::new(&data, 0).unwrap();
        let sub = subtable_of(&data);
        for cp in 0..=0xFFFFu32 {
            let sub_g = sub.glyph(cp);
            assert_eq!(font.nominal_glyph_raw(cp), sub_g, "f4 U+{cp:04X}");
            assert_eq!(
                font.nominal_glyph(cp),
                sub_g.filter(|g| g.0 < font.num_glyphs()),
                "f4 nominal U+{cp:04X}"
            );
        }
    }

    // Format 12 and 13 with 0..=5 sorted disjoint groups.
    for fmt in [12u16, 13] {
        let groups_list: Vec<Vec<(u32, u32, u32)>> = vec![
            vec![],
            vec![(0x41, 0x43, 1)],
            vec![(0x41, 0x43, 1), (0x1F600, 0x1F602, 10)],
            vec![(0x20, 0x22, 1), (0x41, 0x43, 5), (0x1F600, 0x1F602, 20)],
            vec![
                (0x20, 0x22, 1),
                (0x41, 0x43, 5),
                (0x61, 0x63, 10),
                (0x1F600, 0x1F602, 20),
                (0x10FFFD, 0x10FFFE, 30),
            ],
        ];
        for groups in groups_list {
            let data = build_font(cmap(&[(3, 10, cmap12_13(fmt, &groups))]));
            let font = Font::new(&data, 0).unwrap();
            let sub = subtable_of(&data);
            for cp in (0..=0x100u32)
                .chain(0x1F5FE..=0x1F605)
                .chain(0x10FFFB..=0x10FFFF)
            {
                let sub_g = sub.glyph(cp);
                assert_eq!(font.nominal_glyph_raw(cp), sub_g, "fmt {fmt} U+{cp:04X}");
                assert_eq!(
                    font.nominal_glyph(cp),
                    sub_g.filter(|g| g.0 < font.num_glyphs()),
                    "fmt {fmt} nominal U+{cp:04X}"
                );
            }
        }
    }

    // Format 0, 6, 10 remain usable and identical to Subtable::glyph.
    let mut ids0 = [0u8; 256];
    ids0[0x41] = 3;
    let f0 = build_font(cmap(&[(1, 0, cmap0(&ids0))]));
    let font = Font::new(&f0, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x41), Some(GlyphId(3)));
    assert_eq!(font.nominal_glyph(0x41), Some(GlyphId(3)));

    let f6 = build_font(cmap(&[(3, 1, cmap6(0x41, &[4, 5]))]));
    let font = Font::new(&f6, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x41), Some(GlyphId(4)));
    assert_eq!(font.nominal_glyph_raw(0x42), Some(GlyphId(5)));
    assert_eq!(font.nominal_glyph_raw(0x43), None);

    let f10 = build_font(cmap(&[(3, 10, cmap10(0x1F600, &[6, 7]))]));
    let font = Font::new(&f10, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x1F600), Some(GlyphId(6)));
    assert_eq!(font.nominal_glyph_raw(0x1F601), Some(GlyphId(7)));
    assert_eq!(font.nominal_glyph_raw(0x1F602), None);
}
