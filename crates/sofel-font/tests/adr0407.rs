//! Invariant tests for root ADR 0407 (lookup indexes and fixed query costs).

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::read::{GlyphId, Tag};
use sofel_font::var::{Location, Variation};
use sofel_font::{Cff, Font, HbScale};

fn font_with(replace: &[(&'static [u8; 4], Vec<u8>)], remove: &[&[u8; 4]]) -> Vec<u8> {
    let mut tables: Vec<_> = sample_tables()
        .into_iter()
        .filter(|(t, _)| !replace.iter().any(|(r, _)| r == t) && !remove.contains(t))
        .collect();
    tables.extend(replace.iter().cloned());
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

fn delta(glyph: u16, start: u16) -> i16 {
    glyph.wrapping_sub(start) as i16
}

fn os2_page(fs_selection: u16) -> Vec<u8> {
    os2(Os2Spec {
        version: 0,
        fs_selection,
        ..Default::default()
    })
}

fn cmap12_empty() -> Vec<u8> {
    Buf::new().u16(12).u16(0).u32(16).u32(0).u32(0).done()
}

#[test]
fn adr0407_i1_cmap_index_matches_nominal_glyph_and_remaps() {
    let no_cmap = font_with(&[], &[b"cmap"]);
    let empty_f4 = font_with(
        &[(b"cmap", cmap(&[(3, 1, cmap4(&[seg(0xFFFF, 0xFFFF, 1)]))]))],
        &[],
    );
    let empty_f12 = font_with(&[(b"cmap", cmap(&[(3, 10, cmap12_empty())]))], &[]);

    for data in [&no_cmap, &empty_f4, &empty_f12] {
        let f = Font::new(data, 0).unwrap();
        let index = f.cmap_index();
        for c in [0, 0x41, 0xF041, 0x10_FFFF, 0x11_0000, u32::MAX] {
            assert_eq!(index.nominal_glyph(c), None, "{c:#x}");
            assert_eq!(index.nominal_glyph(c), f.nominal_glyph(c), "{c:#x}");
        }
    }

    let symbol = cmap4(&[
        seg(0x41, 0x41, delta(2, 0x41)),
        seg(0xF041, 0xF042, delta(5, 0xF041)),
        seg(0xF17E, 0xF17E, delta(7, 0xF17E)),
        seg(0xF2C2, 0xF2C2, delta(8, 0xF2C2)),
        seg(0xFFFF, 0xFFFF, 1),
    ]);
    let mac4 = cmap4(&[seg(0x41, 0xCA, delta(1, 0x41)), seg(0xFFFF, 0xFFFF, 1)]);
    let mut mac0_ids = [0u8; 256];
    mac0_ids[0x41] = 3;
    mac0_ids[0xA6] = 4; // U+00B6 / U+100B6
    mac0_ids[0xCA] = 5; // U+00A0 / U+100A0
    let mac0 = cmap0(&mac0_ids);

    for data in [
        font_with(&[(b"cmap", cmap(&[(3, 0, symbol.clone())]))], &[]),
        font_with(
            &[
                (b"cmap", cmap(&[(3, 0, symbol.clone())])),
                (b"OS/2", os2_page(0xB200)),
            ],
            &[],
        ),
        font_with(
            &[
                (b"cmap", cmap(&[(3, 0, symbol)])),
                (b"OS/2", os2_page(0xB300)),
            ],
            &[],
        ),
        font_with(&[(b"cmap", cmap(&[(1, 0, mac4.clone())]))], &[]),
        font_with(&[(b"cmap", cmap(&[(1, 0, mac0)]))], &[]),
        font_with(&[(b"cmap", cmap(&[(1, 1, mac4)]))], &[]),
    ] {
        let f = Font::new(&data, 0).unwrap();
        let index = f.cmap_index();
        let mut mapped = 0u32;
        for c in (0..0x11_0100).chain([u32::MAX]) {
            assert_eq!(index.nominal_glyph(c), f.nominal_glyph(c), "{c:#x}");
            mapped += u32::from(index.nominal_glyph(c).is_some());
        }
        assert!(mapped > 0);
    }

    let mac_data = font_with(&[(b"cmap", cmap(&[(1, 0, cmap0(&mac0_ids))]))], &[]);
    let mac_f = Font::new(&mac_data, 0).unwrap();
    let mac_idx = mac_f.cmap_index();
    assert_eq!(mac_idx.nominal_glyph(0x100A0), Some(GlyphId(5)));
    assert_eq!(mac_idx.nominal_glyph(0x100B6), Some(GlyphId(4)));
}

fn cff_otf(sids: &[u16], strings: &[&str]) -> Vec<u8> {
    let mut s = Cff1Spec::default();
    s.charstrings = vec![vec![14]; sids.len() + 1];
    let mut charset = vec![0u8];
    for sid in sids {
        charset.extend(sid.to_be_bytes());
    }
    s.charset = Some(charset);
    s.strings = strings.iter().map(|x| x.as_bytes().to_vec()).collect();
    otto_font(sids.len() as u16 + 1, vec![(b"CFF ", cff1(&s))])
}

fn cff_otf_bytes(sids: &[u16], strings: &[&[u8]]) -> Vec<u8> {
    let mut s = Cff1Spec::default();
    s.charstrings = vec![vec![14]; sids.len() + 1];
    let mut charset = vec![0u8];
    for sid in sids {
        charset.extend(sid.to_be_bytes());
    }
    s.charset = Some(charset);
    s.strings = strings.iter().map(|x| x.to_vec()).collect();
    otto_font(sids.len() as u16 + 1, vec![(b"CFF ", cff1(&s))])
}

#[test]
fn adr0407_i2_glyph_name_hash_matches_binary_search() {
    // 0 names (post v3, no CFF).
    let no_names = font_with(&[(b"post", post_header(0x0003_0000).done())], &[]);
    let f = Font::new(&no_names, 0).unwrap();
    let mut buf = vec![0u32; f.glyph_names_len()];
    let names = f.glyph_names(&mut buf).unwrap();
    assert_eq!(names.glyph_from_name(b".notdef"), None);
    assert_eq!(names.glyph_from_name(b""), None);

    // 1 name (post v2 with 1 glyph).
    let one_post = font_with(&[(b"post", post2(&[0], &[]))], &[]);
    let f = Font::new(&one_post, 0).unwrap();
    let mut buf = vec![0u32; f.glyph_names_len()];
    let names = f.glyph_names(&mut buf).unwrap();
    assert_eq!(names.glyph_from_name(b".notdef"), Some(GlyphId(0)));
    assert_eq!(names.glyph_from_name(b"A"), None);
    assert_eq!(
        f.glyph_names_from(&buf)
            .unwrap()
            .glyph_from_name(b".notdef"),
        Some(GlyphId(0))
    );

    // 1 name (CFF with 1 glyph).
    let one_cff = cff_otf(&[], &[]);
    let f = Font::new(&one_cff, 0).unwrap();
    let mut buf = vec![0u32; f.glyph_names_len()];
    let names = f.glyph_names(&mut buf).unwrap();
    assert_eq!(names.glyph_from_name(b".notdef"), Some(GlyphId(0)));
    assert_eq!(names.glyph_from_name(b"missing"), None);

    // Duplicate names in post v2: must return the same glyph as binary search.
    let dup_post = font_with(
        &[(
            b"post",
            post2(&[0, 36, 258, 259, 258, 260], &["dup", "uniq", "a\0b"]),
        )],
        &[],
    );
    let f = Font::new(&dup_post, 0).unwrap();
    let mut buf = vec![0u32; f.glyph_names_len()];
    let dup_gid = {
        let names = f.glyph_names(&mut buf).unwrap();
        let dup_gid = names.glyph_from_name(b"dup");
        assert!(dup_gid == Some(GlyphId(2)) || dup_gid == Some(GlyphId(4)));
        assert_eq!(names.glyph_from_name(b"uniq"), Some(GlyphId(3)));
        assert_eq!(names.glyph_from_name(b"a\0b"), Some(GlyphId(5)));
        assert_eq!(names.glyph_from_name(b"a"), None);
        assert_eq!(names.glyph_from_name(b""), None);
        dup_gid
    };
    assert_eq!(
        f.glyph_names_from(&buf).unwrap().glyph_from_name(b"dup"),
        dup_gid
    );

    // Duplicate names and NUL bytes in CFF.
    let cff_nul = cff_otf_bytes(&[34, 391, 34, 392, 393], &[b"A", b"a\0b", b"a"]);
    let f = Font::new(&cff_nul, 0).unwrap();
    let mut buf = vec![0u32; f.glyph_names_len()];
    let expected: Vec<_> = {
        let names = f.glyph_names(&mut buf).unwrap();
        assert_eq!(names.glyph_from_name(b"A"), Some(GlyphId(1)));
        assert_eq!(names.glyph_from_name(b"a"), Some(GlyphId(5)));
        assert_eq!(names.glyph_from_name(b"a\0b"), Some(GlyphId(4)));
        assert_eq!(names.glyph_from_name(b"a\0c"), Some(GlyphId(4)));
        assert_eq!(names.glyph_from_name(b"missing"), None);
        assert_eq!(names.glyph_from_name(b""), None);
        [
            &b".notdef"[..],
            b"A",
            b"a",
            b"a\0b",
            b"a\0c",
            b"missing",
            b"",
        ]
        .into_iter()
        .map(|q| (q, names.glyph_from_name(q)))
        .collect()
    };
    let names2 = f.glyph_names_from(&buf).unwrap();
    for (query, want) in expected {
        assert_eq!(names2.glyph_from_name(query), want);
    }
}

fn fvar_one_axis() -> Vec<u8> {
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 0, 0x10000] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    fvar
}

fn hvar_with_subtables(deltas: &[i16]) -> Vec<u8> {
    // 1 region at peak 1.0 (0x4000).
    let header_len = 8 + 4 * deltas.len();
    let region_list_len = 4 + 6;
    let mut store = Buf::new()
        .u16(1)
        .u32(header_len as u32)
        .u16(deltas.len() as u16);
    let mut at = header_len + region_list_len;
    for _ in deltas {
        store = store.u32(at as u32);
        // itemCount(2) + wordDeltaCount(2) + regionIndexCount(2) + regionIndex(2) + 1 delta(2)
        at += 10;
    }
    store = store.u16(1).u16(1).i16(0).i16(0x4000).i16(0x4000);
    for &delta in deltas {
        store = store.u16(1).u16(1).u16(1).u16(0).i16(delta);
    }
    let store_bytes = store.done();

    // DeltaSetIndexMap format 0, entryFormat = 0x03 (width 1 byte, 4 inner bits -> outer = g, inner = 0).
    let mut map = Buf::new().u8(0).u8(0x03).u16(deltas.len() as u16);
    for outer in 0..deltas.len() {
        map = map.u8((outer as u8) << 4);
    }
    let map_bytes = map.done();

    let store_offset = 20u32;
    let map_offset = store_offset + store_bytes.len() as u32;
    Buf::new()
        .u32(0x0001_0000)
        .u32(store_offset)
        .u32(map_offset)
        .u32(0)
        .u32(0)
        .bytes(&store_bytes)
        .bytes(&map_bytes)
        .done()
}

#[test]
fn adr0407_i3_hvar_subtables_and_missing_os2_hhea_match() {
    // 4 subtables vs 5 subtables in HVAR.
    for deltas in [vec![10, 20, 30, 40], vec![10, 20, 30, 40, 50]] {
        let mut tables = sample_tables_with_glyf();
        tables.push((b"fvar", fvar_one_axis()));
        tables.push((b"HVAR", hvar_with_subtables(&deltas)));
        tables.sort_by_key(|(t, _)| **t);
        let bytes = sfnt(&tables);
        let font = Font::new(&bytes, 0).unwrap();
        let mut loc = Location::new(
            &font,
            None,
            &[Variation {
                tag: Tag::new(b"wght"),
                value: 1.0,
            }],
        );
        // Unprepared path.
        for (gid, &delta) in deltas.iter().enumerate() {
            let g = GlyphId(gid as u32);
            let base = font.default_instance().advance(g);
            assert_eq!(
                font.instance(&loc).advance(g),
                (base as i32 + i32::from(delta)) as u32,
                "unprepared subtable {gid}"
            );
        }
        // Prepared path (outers 0..4 use prepared fast path; outer >= 4 falls back).
        loc.prepare(&font);
        for (gid, &delta) in deltas.iter().enumerate() {
            let g = GlyphId(gid as u32);
            let base = font.default_instance().advance(g);
            assert_eq!(
                font.instance(&loc).advance(g),
                (base as i32 + i32::from(delta)) as u32,
                "prepared subtable {gid}"
            );
        }
    }

    // Missing OS/2 and missing hhea metric selection & fallbacks.
    let no_os2 = font_with(&[], &[b"OS/2"]);
    let no_hhea = font_with(&[], &[b"hhea"]);
    let no_os2_or_hhea = font_with(&[], &[b"OS/2", b"hhea"]);
    let mut empty_os2_bytes = os2(Os2Spec {
        fs_selection: 0x0080, // USE_TYPO_METRICS, but all has_data fields are 0
        weight_class: 0,
        first_char: 0,
        last_char: 0,
        typo: (777, -222, 111),
        ..Default::default()
    });
    empty_os2_bytes[6..8].copy_from_slice(&[0, 0]); // usWidthClass = 0
    let empty_os2 = font_with(&[(b"OS/2", empty_os2_bytes)], &[]);
    let typo_os2 = font_with(
        &[(
            b"OS/2",
            os2(Os2Spec {
                fs_selection: 0x0080,
                weight_class: 400,
                typo: (777, -222, 111),
                ..Default::default()
            }),
        )],
        &[],
    );

    let f_no_os2 = Font::new(&no_os2, 0).unwrap();
    let f_no_hhea = Font::new(&no_hhea, 0).unwrap();
    let f_none = Font::new(&no_os2_or_hhea, 0).unwrap();
    let f_empty_os2 = Font::new(&empty_os2, 0).unwrap();
    let f_typo_os2 = Font::new(&typo_os2, 0).unwrap();

    // sample_tables hhea has ascender=800, descender=-200, line_gap=90, upem=1000.
    assert_eq!(
        (
            f_no_os2.default_instance().h_extents().ascender,
            f_no_os2.default_instance().h_extents().descender,
            f_no_os2.default_instance().h_extents().line_gap
        ),
        (800, -200, 90)
    );
    assert_eq!(
        (
            f_empty_os2.default_instance().h_extents().ascender,
            f_empty_os2.default_instance().h_extents().descender,
            f_empty_os2.default_instance().h_extents().line_gap
        ),
        (800, -200, 90)
    );
    assert_eq!(
        (
            f_typo_os2.default_instance().h_extents().ascender,
            f_typo_os2.default_instance().h_extents().descender,
            f_typo_os2.default_instance().h_extents().line_gap
        ),
        (777, -222, 111)
    );
    // Fallback when neither OS/2 USE_TYPO_METRICS nor hhea is present: 0.8 * upem, asc - upem, 0.
    assert_eq!(
        (
            f_no_hhea.default_instance().h_extents().ascender,
            f_no_hhea.default_instance().h_extents().descender,
            f_no_hhea.default_instance().h_extents().line_gap
        ),
        (800, -200, 0)
    );
    assert_eq!(
        (
            f_none.default_instance().h_extents().ascender,
            f_none.default_instance().h_extents().descender,
            f_none.default_instance().h_extents().line_gap
        ),
        (800, -200, 0)
    );
    // v_advance and v_origin without vmtx follow h_extents.
    assert_eq!(f_typo_os2.default_instance().v_advance(GlyphId(0)), -999);
    assert_eq!(f_no_hhea.default_instance().v_advance(GlyphId(0)), -1000);
    assert_eq!(
        f_typo_os2.default_instance().v_origin(GlyphId(0), |_| None),
        (250, 777)
    );
    assert_eq!(
        f_no_hhea.default_instance().scaled_v_origin(
            &HbScale::unscaled(&f_no_hhea),
            GlyphId(0),
            |_| None
        ),
        (250, 800)
    );

    // CFF CID lookup with and without CharsetIndex matches.
    let mut cff_spec = Cff1Spec::new(vec![vec![14]; 5]);
    cff_spec.private = None;
    cff_spec.cid = Some(CidSpec {
        ros: (0, 0, 0),
        fds: vec![(Vec::new(), Vec::new(), Vec::new())],
        fd_select: vec![0, 0, 0, 0, 0, 0],
    });
    // Range format 1: [first=10, nLeft=2], [first=100, nLeft=0]
    cff_spec.charset = Some(vec![1, 0, 10, 2, 0, 100, 0]);
    let cid_bytes = otto_font(5, vec![(b"CFF ", cff1(&cff_spec))]);
    let cid_font = Font::new(&cid_bytes, 0).unwrap();
    let cff = Cff::new(&cid_font).unwrap();
    let charset = cff.charset().unwrap();
    let mut cidx_buf = vec![0u32; charset.num_ranges()];
    let cidx = charset.index_into(&mut cidx_buf).unwrap();
    for g in 0..6 {
        assert_eq!(cff.cid_with(&cidx, GlyphId(g)), cff.cid(GlyphId(g)));
    }
}
