//! Root ADR 0220: the HarfBuzz path of `sofel-font` reads `head` and
//! `cmap` as HarfBuzz's sanitizers and lookups do. A `head` that fails
//! HarfBuzz's check (`head::sanitize`: 54 bytes, major version 1 and the
//! magic number) counts as missing for `hb_units_per_em`, `style_value`
//! and the HarfBuzz glyf view; a `cmap` whose version is not 0 maps
//! nothing; the encoding records are found by HarfBuzz's binary search
//! in the order the table lists them.
//!
//! The fonts are built here with the test support's `sfnt` (tables in
//! tag order); the fuzz
//! inputs are in `tests/fuzz-inputs/` (see its README.md).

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

use std::path::PathBuf;

use build::{Buf, Os2Spec, Uvs, cmap2, cmap4, cmap8, cmap14_15, hhea, hmtx, maxp05, os2, seg};
use sofel_font::read::cmap::{Cmap, Subtable};
use sofel_font::read::{GlyphId, Tag};
use sofel_font::{Font, FontError, HbScale};

const NUM_GLYPHS: u16 = 16;

// ------------------------------------------------------------ building

/// The fields of a head table that the rows change.
#[derive(Clone, Copy)]
struct HeadFields {
    major: u16,
    minor: u16,
    magic: u32,
    upem: u16,
    mac_style: u16,
    loc_format: i16,
}

impl Default for HeadFields {
    fn default() -> Self {
        HeadFields {
            major: 1,
            minor: 0,
            magic: 0x5F0F_3CF5,
            upem: 2048,
            mac_style: 0,
            loc_format: 0,
        }
    }
}

fn head_bytes(h: HeadFields) -> Vec<u8> {
    Buf::new()
        .u16(h.major)
        .u16(h.minor)
        .i32(0x0001_0000) // fontRevision
        .u32(0) // checksumAdjustment
        .u32(h.magic)
        .u16(0x000B) // flags
        .u16(h.upem)
        .i64(0) // created
        .i64(0) // modified
        .i16(-50) // xMin
        .i16(-200) // yMin
        .i16(950) // xMax
        .i16(800) // yMax
        .u16(h.mac_style)
        .u16(9) // lowestRecPPEM
        .i16(2) // fontDirectionHint
        .i16(h.loc_format)
        .i16(0) // glyphDataFormat
        .done()
}

/// A subtable of an encoding record.
#[derive(Clone)]
enum Sub {
    /// Format 4: "A" to this glyph and "B" to the next one.
    Map(u16),
    /// These bytes.
    Bytes(Vec<u8>),
    /// No subtable: the record's offset is 0.
    Zero,
}

fn format4(glyph: u16) -> Vec<u8> {
    cmap4(&[
        seg(0x41, 0x42, glyph.wrapping_sub(0x41) as i16),
        seg(0xFFFF, 0xFFFF, 1),
    ])
}

/// A cmap table of `version` with these records; the subtables follow
/// the records in record order.
fn cmap_table(version: u16, records: &[(u16, u16, Sub)]) -> Vec<u8> {
    let mut b = Buf::new().u16(version).u16(records.len() as u16);
    let mut offset = 4 + 8 * records.len();
    let mut body = Vec::new();
    for (p, e, sub) in records {
        let bytes = match sub {
            Sub::Map(g) => format4(*g),
            Sub::Bytes(bytes) => bytes.clone(),
            Sub::Zero => Vec::new(),
        };
        let at = if matches!(sub, Sub::Zero) { 0 } else { offset };
        b = b.u16(*p).u16(*e).u32(at as u32);
        offset += bytes.len();
        body.extend_from_slice(&bytes);
    }
    let mut out = b.done();
    out.extend_from_slice(&body);
    out
}

/// The tables of a font. `None` leaves a table out.
#[derive(Clone)]
struct Spec {
    head: Option<Vec<u8>>,
    bhed: Option<Vec<u8>>,
    /// hhea and hmtx.
    metrics: bool,
    cmap: Option<Vec<u8>>,
    os2: Option<Vec<u8>>,
    /// glyf and loca.
    glyf: Option<(Vec<u8>, Vec<u8>)>,
}

impl Default for Spec {
    /// The font of the ADR's investigation: head (unitsPerEm 2048),
    /// hhea, hmtx, maxp and a cmap with one (3, 1) format 4 subtable
    /// mapping U+0041 and U+0042 to glyphs 1 and 2.
    fn default() -> Self {
        Spec {
            head: Some(head_bytes(HeadFields::default())),
            bhed: None,
            metrics: true,
            cmap: Some(cmap_table(0, &[(3, 1, Sub::Map(1))])),
            os2: None,
            glyf: None,
        }
    }
}

impl Spec {
    fn with_head(h: HeadFields) -> Spec {
        Spec {
            head: Some(head_bytes(h)),
            ..Spec::default()
        }
    }

    fn with_cmap(version: u16, records: &[(u16, u16, Sub)]) -> Spec {
        Spec {
            cmap: Some(cmap_table(version, records)),
            ..Spec::default()
        }
    }

    fn without_metrics(self) -> Spec {
        Spec {
            metrics: false,
            ..self
        }
    }

    fn build(&self) -> Vec<u8> {
        let long: Vec<(u16, i16)> = (0..NUM_GLYPHS).map(|g| (600 + g, 10)).collect();
        let mut tables: Vec<(Tag, Vec<u8>)> = vec![(Tag::new(b"maxp"), maxp05(NUM_GLYPHS))];
        let mut add = |tag: &[u8; 4], data: &Option<Vec<u8>>| {
            if let Some(d) = data {
                tables.push((Tag::new(tag), d.clone()));
            }
        };
        add(b"head", &self.head);
        add(b"bhed", &self.bhed);
        add(b"cmap", &self.cmap);
        add(b"OS/2", &self.os2);
        if self.metrics {
            add(b"hhea", &Some(hhea(NUM_GLYPHS)));
            add(b"hmtx", &Some(hmtx(&long, &[])));
        }
        if let Some((glyf, loca)) = &self.glyf {
            add(b"glyf", &Some(glyf.clone()));
            add(b"loca", &Some(loca.clone()));
        }
        tables.sort_by_key(|(t, _)| *t);
        let tags: Vec<[u8; 4]> = tables.iter().map(|(t, _)| t.0).collect();
        let refs: Vec<(&[u8; 4], Vec<u8>)> =
            tags.iter().zip(tables).map(|(t, (_, d))| (t, d)).collect();
        build::sfnt(&refs)
    }
}

/// The font of a `diff_shape` input: after the first three bytes, as
/// many bytes as the first two give.
fn fuzz_font(input: &[u8]) -> &[u8] {
    let n = usize::from(u16::from_be_bytes([input[0], input[1]]));
    let rest = &input[3..];
    &rest[..n.min(rest.len())]
}

/// The fuzz inputs are compiled in, so the tests also run where there is
/// no file system (wasm32-wasip1).
fn fuzz_input(name: &str) -> Vec<u8> {
    match name {
        "adr0220-fuzz-cmap-version.bin" => {
            include_bytes!("fuzz-inputs/adr0220-fuzz-cmap-version.bin").to_vec()
        }
        "adr0220-fuzz-unsorted-records.bin" => {
            include_bytes!("fuzz-inputs/adr0220-fuzz-unsorted-records.bin").to_vec()
        }
        "adr0220-fuzz-head-magic.bin" => {
            include_bytes!("fuzz-inputs/adr0220-fuzz-head-magic.bin").to_vec()
        }
        "adr0220-min-cmap-version.bin" => {
            include_bytes!("fuzz-inputs/adr0220-min-cmap-version.bin").to_vec()
        }
        "adr0220-min-unsorted-records.bin" => {
            include_bytes!("fuzz-inputs/adr0220-min-unsorted-records.bin").to_vec()
        }
        "adr0220-min-head-magic.bin" => {
            include_bytes!("fuzz-inputs/adr0220-min-head-magic.bin").to_vec()
        }
        _ => panic!("unknown fuzz input {name}"),
    }
}

/// A `diff_shape` input of `font` and the text "AB".
fn as_fuzz_input(font: &[u8]) -> Vec<u8> {
    let mut out = (font.len() as u16).to_be_bytes().to_vec();
    out.push(0);
    out.extend_from_slice(font);
    out.extend_from_slice(b"AB\0");
    out
}

/// The minimal reproductions of the investigation, as committed in
/// `tests/fuzz-inputs/`.
fn minimal_reproductions() -> [(&'static str, Vec<u8>); 3] {
    [
        (
            "adr0220-min-cmap-version.bin",
            Spec::with_cmap(2, &[(3, 1, Sub::Map(1))]).build(),
        ),
        (
            "adr0220-min-unsorted-records.bin",
            Spec::with_cmap(0, &[(4, 3, Sub::Map(1)), (3, 1, Sub::Map(1))]).build(),
        ),
        (
            "adr0220-min-head-magic.bin",
            Spec::with_head(HeadFields {
                magic: 0x1234_5678,
                ..HeadFields::default()
            })
            .without_metrics()
            .build(),
        ),
    ]
}

// ------------------------------------------------- the reference search

/// HarfBuzz's `find_best_subtable` order.
const ORDER: [(u16, u16); 11] = [
    (3, 0),
    (3, 10),
    (0, 6),
    (0, 4),
    (3, 1),
    (0, 3),
    (0, 2),
    (0, 1),
    (0, 0),
    (1, 0),
    (1, 0xFFFF),
];

/// HarfBuzz's `EncodingRecord::cmp` of a record against the key,
/// called as `_hb_cmp_method` does: the sign of key minus record.
fn hb_cmp(key: (u16, u16), record: (u16, u16)) -> i32 {
    let sign = |a: u16, b: u16| i32::from(a > b) - i32::from(a < b);
    let ret = sign(key.0, record.0);
    if ret != 0 {
        return ret;
    }
    if key.1 != 0xFFFF {
        return sign(key.1, record.1);
    }
    0
}

/// `hb_bsearch_impl` over the records as listed.
fn hb_bsearch(key: (u16, u16), records: &[(u16, u16, u32)]) -> Option<usize> {
    let (mut min, mut max) = (0i32, records.len() as i32 - 1);
    while min <= max {
        let mid = ((min as u32 + max as u32) / 2) as i32;
        let r = records[mid as usize];
        let c = hb_cmp(key, (r.0, r.1));
        if c < 0 {
            max = mid - 1;
        } else if c > 0 {
            min = mid + 1;
        } else {
            return Some(mid as usize);
        }
    }
    None
}

/// The reference search: `find_best_subtable` with `find_subtable`,
/// which treats a found record with offset 0 as not found. The index of
/// the record, or `None`.
fn reference(records: &[(u16, u16, u32)]) -> Option<usize> {
    ORDER
        .iter()
        .find_map(|&key| hb_bsearch(key, records).filter(|&i| records[i].2 != 0))
}

fn records_of(font: &[u8]) -> Vec<(u16, u16, u32)> {
    let f = Font::new(font, 0).unwrap();
    let cmap = Cmap::new(f.table(Tag::new(b"cmap")).unwrap()).unwrap();
    cmap.records()
        .map(|r| (r.platform_id, r.encoding_id, r.offset))
        .collect()
}

// --------------------------------------------------------- recordings

/// FNV-1a, 64 bits.
#[derive(Clone, Copy)]
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    fn bytes(mut self, data: &[u8]) -> Fnv {
        for &b in data {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
        self
    }
    fn str(self, s: &str) -> Fnv {
        self.bytes(s.as_bytes()).bytes(&[0xFF])
    }
    fn u32(self, v: u32) -> Fnv {
        self.bytes(&v.to_le_bytes())
    }
    fn glyph(self, g: Option<GlyphId>) -> Fnv {
        self.u32(g.map_or(u32::MAX, |g| g.0))
    }
}

// ------------------------------------------------------------------ I1

fn assert_maps_nothing(what: &str, data: &[u8], uvs: bool) {
    let font = Font::new(data, 0).unwrap();
    for c in 0..=0xFFFFu32 {
        assert_eq!(font.nominal_glyph(c), None, "{what}: U+{c:04X}");
        assert_eq!(font.nominal_glyph_raw(c), None, "{what}: U+{c:04X}");
        if uvs {
            assert_eq!(font.variation_glyph(c, 0xFE00), None, "{what}: U+{c:04X}");
            assert_eq!(
                font.variation_glyph_raw(c, 0xFE00),
                None,
                "{what}: U+{c:04X}"
            );
        }
    }
}

/// (0, 5) format 14 mapping U+0041 U+FE00 to glyph 7 and U+0042 U+FE00
/// to the default glyph.
fn format14() -> Vec<u8> {
    cmap14_15(
        false,
        &[Uvs {
            selector: 0xFE00,
            defaults: Some(vec![(0x42, 0)]),
            mappings: Some(vec![(0x41, 7)]),
        }],
    )
}

#[test]
fn adr0220_i1_nonzero_cmap_version_maps_nothing() {
    // The version 0 font maps, so the fonts below differ only in the
    // version.
    let zero = Spec::with_cmap(0, &[(3, 1, Sub::Map(1))]).build();
    let font = Font::new(&zero, 0).unwrap();
    assert_eq!(font.nominal_glyph_raw(0x41), Some(GlyphId(1)));
    for version in [1, 2, 0xFFFF] {
        let data = Spec::with_cmap(version, &[(3, 1, Sub::Map(1))]).build();
        assert_maps_nothing(&format!("version {version}"), &data, true);
    }
    let records = |version| {
        Spec::with_cmap(
            version,
            &[(0, 5, Sub::Bytes(format14())), (3, 1, Sub::Map(1))],
        )
        .build()
    };
    let zero = records(0);
    let font = Font::new(&zero, 0).unwrap();
    assert_eq!(font.variation_glyph(0x41, 0xFE00), Some(GlyphId(7)));
    assert_eq!(font.variation_glyph_raw(0x42, 0xFE00), Some(GlyphId(2)));
    assert_maps_nothing("version 1 with (0, 5)", &records(1), true);
}

#[test]
fn adr0220_i1_fuzz_input_with_cmap_version_0x7900_maps_nothing() {
    let input = fuzz_input("adr0220-fuzz-cmap-version.bin");
    let data = fuzz_font(&input);
    let font = Font::new(data, 0).unwrap();
    let cmap = Cmap::new(font.table(Tag::new(b"cmap")).unwrap()).unwrap();
    assert_eq!(cmap.version(), 0x7900);
    assert_maps_nothing("crash-bbcad6fc", data, true);
    let (name, built) = &minimal_reproductions()[0];
    assert_eq!(&fuzz_input(name), &as_fuzz_input(built), "{name}");
    assert_maps_nothing(name, fuzz_font(&fuzz_input(name)), true);
}

// ------------------------------------------------------------------ I2

/// The index of the record whose subtable `nominal_glyph_raw('A')`
/// reads, when record `i` maps "A" to glyph `10 + i`.
fn chosen(data: &[u8]) -> Option<usize> {
    let font = Font::new(data, 0).unwrap();
    font.nominal_glyph_raw(0x41).map(|g| g.0 as usize - 10)
}

fn records_font(keys: &[(u16, u16)]) -> Vec<u8> {
    let records: Vec<_> = keys
        .iter()
        .enumerate()
        .map(|(i, &(p, e))| (p, e, Sub::Map(10 + i as u16)))
        .collect();
    Spec::with_cmap(0, &records).build()
}

#[test]
fn adr0220_i2_boundary_rows_choose_the_reference_record() {
    // (keys, the record the ADR's table expects)
    let rows: [(&[(u16, u16)], Option<usize>); 7] = [
        (&[(3, 1)], Some(0)),
        (&[], None),
        (&[(4, 3), (3, 1)], None),
        (&[(3, 1), (0, 3)], Some(0)),
        (&[(1, 1), (1, 2), (1, 3)], Some(1)),
        (&[(1, 1), (1, 2)], Some(0)),
        (&[(3, 1), (3, 1), (3, 1)], Some(1)),
    ];
    for (keys, want) in rows {
        let data = records_font(keys);
        assert_eq!(reference(&records_of(&data)), want, "{keys:?}");
        assert_eq!(chosen(&data), want, "{keys:?}");
    }
    // (0, 3) readable and (3, 1) with offset 0: (3, 1) is found but has
    // no subtable, so the search goes on to (0, 3).
    let data = Spec::with_cmap(0, &[(0, 3, Sub::Map(10)), (3, 1, Sub::Zero)]).build();
    assert_eq!(reference(&records_of(&data)), Some(0));
    assert_eq!(chosen(&data), Some(0));
}

#[test]
fn adr0220_i2_every_small_record_list_chooses_the_reference_record() {
    let keys: Vec<(u16, u16)> = [0u16, 1, 3, 4]
        .iter()
        .flat_map(|&p| [0u16, 1, 2, 3, 0xFFFF].map(|e| (p, e)))
        .collect();
    let mut checked = 0usize;
    for n in 0..=4u32 {
        for code in 0..keys.len().pow(n) {
            let mut rest = code;
            let list: Vec<(u16, u16)> = (0..n)
                .map(|_| {
                    let k = keys[rest % keys.len()];
                    rest /= keys.len();
                    k
                })
                .collect();
            let data = records_font(&list);
            assert_eq!(
                chosen(&data),
                reference(&records_of(&data)),
                "records {list:?}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 1 + 20 + 400 + 8000 + 160_000);
}

#[test]
fn adr0220_i2_fuzz_input_with_unsorted_records_chooses_the_reference_record() {
    let input = fuzz_input("adr0220-fuzz-unsorted-records.bin");
    let data = fuzz_font(&input);
    let records = records_of(data);
    assert_eq!(
        records.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(),
        [(2048, 3), (3, 1)]
    );
    assert_eq!(reference(&records), None);
    let font = Font::new(data, 0).unwrap();
    for c in 0..=0xFFFFu32 {
        assert_eq!(font.nominal_glyph_raw(c), None, "U+{c:04X}");
        assert_eq!(font.nominal_glyph(c), None, "U+{c:04X}");
    }
    let (name, built) = &minimal_reproductions()[1];
    assert_eq!(&fuzz_input(name), &as_fuzz_input(built), "{name}");
    assert_eq!(chosen(fuzz_font(&fuzz_input(name))), None);
}

// ------------------------------------------------------------------ I3

#[test]
fn adr0220_i3_unusable_chosen_subtable_maps_nothing() {
    let format2 = {
        let keys = [0u16; 256];
        cmap2(&keys, &[(0x41, 0, vec![5])])
    };
    let format8 = cmap8(&[0u8; 8192], &[(0x41, 0x41, 5)]);
    let format15 = cmap14_15(
        true,
        &[Uvs {
            selector: 0xFE00,
            defaults: None,
            mappings: Some(vec![(0x41, 7)]),
        }],
    );
    // An unknown format: the subtable cannot be read.
    let unreadable = Buf::new().u16(99).u16(0).u32(0).done();
    let font_with =
        |sub: Vec<u8>| Spec::with_cmap(0, &[(0, 3, Sub::Map(1)), (3, 1, Sub::Bytes(sub))]).build();
    for (what, sub) in [
        ("format 14", format14()),
        ("format 15", format15),
        ("unreadable", unreadable),
    ] {
        let data = font_with(sub);
        assert_eq!(reference(&records_of(&data)), Some(1), "{what}");
        let font = Font::new(&data, 0).unwrap();
        for c in 0..=0xFFFFu32 {
            assert_eq!(font.nominal_glyph_raw(c), None, "{what}: U+{c:04X}");
            assert_eq!(font.nominal_glyph(c), None, "{what}: U+{c:04X}");
        }
    }
    for (what, sub) in [("format 2", format2), ("format 8", format8)] {
        let data = font_with(sub);
        let font = Font::new(&data, 0).unwrap();
        for c in 0..=0xFFFFu32 {
            assert_eq!(font.nominal_glyph_raw(c), None, "{what}: U+{c:04X}");
        }
        assert_eq!(font.nominal_glyph(0x41), Some(GlyphId(5)), "{what}");
        assert_eq!(font.nominal_glyph(0x42), None, "{what}");
    }
}

// ------------------------------------------------------------------ I4

fn testdata_root() -> PathBuf {
    std::env::var_os("SOFEL_TESTDATA").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"),
        PathBuf::from,
    )
}

/// The font files of HarfBuzz's tests that I4 reads, sorted.
fn harfbuzz_test_fonts() -> Vec<PathBuf> {
    let root = testdata_root().join("harfbuzz/test");
    let mut out = Vec::new();
    let mut pending = vec![
        root.join("api/fonts"),
        root.join("fuzzing/fonts"),
        root.join("shape/data"),
        root.join("subset/data/fonts"),
    ];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase);
            if matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc" | "otc")) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// I4's condition on a font's cmap.
fn i4_applies(font: &Font<'_>) -> bool {
    let Some(cmap) = font
        .table(Tag::new(b"cmap"))
        .and_then(|d| Cmap::new(d).ok())
    else {
        return false;
    };
    if cmap.version() != 0 {
        return false;
    }
    let records: Vec<_> = cmap.records().collect();
    let keys: Vec<(u16, u16)> = records
        .iter()
        .map(|r| (r.platform_id, r.encoding_id))
        .collect();
    keys.windows(2).all(|w| w[0] < w[1])
        && keys.iter().filter(|k| k.0 == 1).count() <= 1
        && records
            .iter()
            .filter(|r| {
                ORDER
                    .iter()
                    .any(|&(p, e)| r.platform_id == p && (e == 0xFFFF || r.encoding_id == e))
            })
            .all(|r| {
                r.offset != 0
                    && r.subtable()
                        .is_ok_and(|s: Subtable<'_>| !matches!(s.format(), 14 | 15))
            })
}

/// The four functions over a range of characters (and, for a font with
/// a (0, 5) record, of variation sequences).
fn i4_digest(font: &Font<'_>, has_uvs: bool) -> Fnv {
    let mut h = Fnv::new();
    let chars = (0..=0x2FFFFu32)
        .chain(0xE0000..=0xE01FF)
        .chain(0x10FF00..=0x10FFFF);
    for c in chars.clone() {
        h = h
            .glyph(font.nominal_glyph(c))
            .glyph(font.nominal_glyph_raw(c));
    }
    if has_uvs {
        for c in (0..=0xFFFFu32).chain(0x20000..=0x2FFFF) {
            for s in (0xFE00..=0xFE0Fu32).chain(0xE0100..=0xE0103) {
                h = h
                    .glyph(font.variation_glyph(c, s))
                    .glyph(font.variation_glyph_raw(c, s));
            }
        }
    }
    h
}

/// Recorded with the implementation of commit 540ecde6 (before this
/// ADR): the number of faces I4 applies to and the digest of the four
/// functions over them.
const I4_RECORDED: (usize, u64) = (893, 18_249_421_936_313_140_243);

#[test]
fn adr0220_i4_sorted_usable_records_keep_previous_lookups() {
    let root = testdata_root();
    let mut total = Fnv::new();
    let mut faces = 0usize;
    for path in harfbuzz_test_fonts() {
        let data = std::fs::read(&path).unwrap();
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for index in 0..256 {
            let Ok(font) = Font::new(&data, index) else {
                break;
            };
            if !i4_applies(&font) {
                continue;
            }
            let has_uvs = font
                .table(Tag::new(b"cmap"))
                .and_then(|d| Cmap::new(d).ok())
                .is_some_and(|c| {
                    c.records()
                        .any(|r| (r.platform_id, r.encoding_id) == (0, 5))
                });
            let digest = i4_digest(&font, has_uvs);
            total = total.str(&rel).u32(index).bytes(&digest.0.to_le_bytes());
            faces += 1;
        }
    }
    if faces == 0 && std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none() {
        return;
    }
    assert_eq!((faces, total.0), I4_RECORDED);
}

// ---------------------------------------------------- I5, I6, I7 rows

fn advance_1(data: &[u8]) -> u32 {
    let font = Font::new(data, 0).unwrap();
    font.default_instance().advance(GlyphId(1))
}

#[test]
fn adr0220_i5_failed_head_check_gives_1000_and_half_em() {
    for magic in [0x5F0F_3CF4, 0x1234_5678] {
        let data = Spec::with_head(HeadFields {
            magic,
            ..HeadFields::default()
        })
        .without_metrics()
        .build();
        let font = Font::new(&data, 0).unwrap();
        assert!(font.hb_head().is_none(), "{magic:#x}");
        assert_eq!(font.hb_units_per_em(), 1000, "{magic:#x}");
        assert_eq!(font.units_per_em(), 2048, "{magic:#x}");
        assert_eq!(font.head().magic_number(), magic);
        for g in 0..NUM_GLYPHS as u32 + 2 {
            assert_eq!(
                font.default_instance().advance(GlyphId(g)),
                500,
                "{magic:#x}"
            );
        }
    }
    // 53 bytes, or major version 2: Font::new fails as before, and the
    // shaping face uses 1000.
    let short = {
        let mut h = head_bytes(HeadFields::default());
        h.truncate(53);
        h
    };
    let major2 = head_bytes(HeadFields {
        major: 2,
        ..HeadFields::default()
    });
    for (what, head) in [("53 bytes", short), ("major 2", major2)] {
        let data = Spec {
            head: Some(head),
            ..Spec::default()
        }
        .build();
        assert!(
            matches!(Font::new(&data, 0), Err(FontError::NoHead)),
            "{what}"
        );
        let font = Font::for_shaping(&data, 0).unwrap();
        assert!(font.hb_head().is_none(), "{what}");
        assert_eq!(font.hb_units_per_em(), 1000, "{what}");
        assert_eq!(font.units_per_em(), 1000, "{what}");
    }
    // No head, a valid bhed, no outlines: FreeType's head is bhed,
    // HarfBuzz's is missing.
    let data = Spec {
        head: None,
        bhed: Some(head_bytes(HeadFields::default())),
        ..Spec::default()
    }
    .without_metrics()
    .build();
    let font = Font::new(&data, 0).unwrap();
    assert!(font.hb_head().is_none());
    assert_eq!(font.units_per_em(), 2048);
    assert_eq!(font.hb_units_per_em(), 1000);
    assert_eq!(advance_1(&data), 500);
    let font = Font::for_shaping(&data, 0).unwrap();
    assert!(font.hb_head().is_none());
    assert_eq!(font.hb_units_per_em(), 1000);
}

#[test]
fn adr0220_i5_fuzz_input_with_bad_magic_number_gives_1000() {
    let input = fuzz_input("adr0220-fuzz-head-magic.bin");
    let data = fuzz_font(&input);
    let font = Font::new(data, 0).unwrap();
    assert_ne!(font.head().magic_number(), 0x5F0F_3CF5);
    assert!(font.hb_head().is_none());
    assert_eq!(font.hb_units_per_em(), 1000);
    assert_eq!(font.default_instance().advance(GlyphId(0)), 500);
    let (name, built) = &minimal_reproductions()[2];
    assert_eq!(&fuzz_input(name), &as_fuzz_input(built), "{name}");
    let input = fuzz_input(name);
    let font = Font::new(fuzz_font(&input), 0).unwrap();
    assert_eq!(font.hb_units_per_em(), 1000);
    assert_eq!(font.default_instance().advance(GlyphId(1)), 500);
}

#[test]
fn adr0220_i6_passing_head_check_keeps_units_per_em() {
    // (unitsPerEm, minor, hb_units_per_em, advance without hmtx)
    for (upem, minor, want, advance) in [
        (2048, 0, 2048, 1024),
        (2048, 1, 2048, 1024),
        (15, 0, 1000, 500),
        (16, 0, 16, 8),
        (16384, 0, 16384, 8192),
        (16385, 0, 1000, 500),
    ] {
        let spec = Spec::with_head(HeadFields {
            upem,
            minor,
            ..HeadFields::default()
        });
        let data = spec.clone().build();
        let font = Font::new(&data, 0).unwrap();
        let head = font.hb_head().expect("head passes the check");
        assert_eq!(head.units_per_em(), upem);
        assert_eq!(font.hb_units_per_em(), want, "{upem} 1.{minor}");
        assert_eq!(font.units_per_em(), upem);
        assert_eq!(
            advance_1(&spec.without_metrics().build()),
            advance,
            "{upem}"
        );
        let font = Font::for_shaping(&data, 0).unwrap();
        assert_eq!(font.hb_units_per_em(), want);
    }
}

/// Every font of the boundary table, by name.
fn boundary_fonts() -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let mut push = |name: String, spec: Spec| out.push((name, spec.build()));
    push("default".into(), Spec::default());
    for v in [1u16, 2, 0xFFFF] {
        push(
            format!("cmap version {v}"),
            Spec::with_cmap(v, &[(3, 1, Sub::Map(1))]),
        );
    }
    push(
        "cmap version 1 with (0, 5)".into(),
        Spec::with_cmap(1, &[(0, 5, Sub::Bytes(format14())), (3, 1, Sub::Map(1))]),
    );
    let rows: [&[(u16, u16)]; 6] = [
        &[],
        &[(4, 3), (3, 1)],
        &[(3, 1), (0, 3)],
        &[(1, 1), (1, 2), (1, 3)],
        &[(1, 1), (1, 2)],
        &[(3, 1), (3, 1), (3, 1)],
    ];
    for keys in rows {
        let records: Vec<_> = keys
            .iter()
            .enumerate()
            .map(|(i, &(p, e))| (p, e, Sub::Map(1 + i as u16)))
            .collect();
        push(format!("records {keys:?}"), Spec::with_cmap(0, &records));
    }
    push(
        "(0, 3) format 4, (3, 1) format 14".into(),
        Spec::with_cmap(0, &[(0, 3, Sub::Map(1)), (3, 1, Sub::Bytes(format14()))]),
    );
    push(
        "(3, 1) offset 0".into(),
        Spec::with_cmap(0, &[(0, 3, Sub::Map(1)), (3, 1, Sub::Zero)]),
    );
    for magic in [0x5F0F_3CF4u32, 0x1234_5678] {
        push(
            format!("magic {magic:#x}"),
            Spec::with_head(HeadFields {
                magic,
                ..HeadFields::default()
            })
            .without_metrics(),
        );
    }
    push(
        "head 1.1".into(),
        Spec::with_head(HeadFields {
            minor: 1,
            ..HeadFields::default()
        })
        .without_metrics(),
    );
    for upem in [15u16, 16] {
        push(
            format!("unitsPerEm {upem}"),
            Spec::with_head(HeadFields {
                upem,
                ..HeadFields::default()
            })
            .without_metrics(),
        );
    }
    let mut short = head_bytes(HeadFields::default());
    short.truncate(53);
    push(
        "head 53 bytes".into(),
        Spec {
            head: Some(short),
            ..Spec::default()
        },
    );
    push(
        "head major 2".into(),
        Spec::with_head(HeadFields {
            major: 2,
            ..HeadFields::default()
        }),
    );
    push(
        "bhed only".into(),
        Spec {
            head: None,
            bhed: Some(head_bytes(HeadFields::default())),
            ..Spec::default()
        }
        .without_metrics(),
    );
    for (name, spec) in style_fonts() {
        push(name.into(), spec);
    }
    for broken in [false, true] {
        push(format!("glyf, magic broken {broken}"), glyf_font(broken));
    }
    out
}

#[test]
fn adr0220_i7_head_and_units_per_em_are_unchanged() {
    let mut h = Fnv::new();
    for (name, data) in boundary_fonts() {
        h = h.str(&name);
        // A 53-byte or major 2 head: Font::new fails as before.
        for font in [Font::new(&data, 0).ok(), Font::for_shaping(&data, 0).ok()] {
            let Some(font) = font else {
                h = h.str("no font");
                continue;
            };
            let head = font.head();
            h = h
                .u32(u32::from(font.units_per_em()))
                .u32(u32::from(head.major_version()))
                .u32(u32::from(head.minor_version()))
                .u32(head.magic_number())
                .u32(u32::from(head.units_per_em()))
                .u32(u32::from(head.mac_style()))
                .u32(head.index_to_loc_format() as u32)
                .u32(head.glyph_data_format() as u32);
        }
    }
    assert_eq!(h.0, I7_RECORDED);
}

/// Recorded with the implementation of commit 540ecde6: `Font::head()`
/// and `Font::units_per_em()` of every boundary font.
const I7_RECORDED: u64 = 16_679_205_388_636_474_591;

// ------------------------------------------------------------------ I8

/// Recorded with the implementation of commit 540ecde6: the validator's
/// diagnostics of every boundary font.
const I8_RECORDED: u64 = 4_447_181_513_110_743_987;

#[test]
fn adr0220_i8_diagnostics_are_unchanged() {
    let mut h = Fnv::new();
    let mut fonts = boundary_fonts();
    for (name, built) in minimal_reproductions() {
        fonts.push((name.into(), built));
    }
    for name in [
        "adr0220-fuzz-cmap-version.bin",
        "adr0220-fuzz-head-magic.bin",
        "adr0220-fuzz-unsorted-records.bin",
    ] {
        fonts.push((name.into(), fuzz_font(&fuzz_input(name)).to_vec()));
    }
    for (name, data) in fonts {
        let sfnt = sofel_font::read::sfnt::Sfnt::new(&data).unwrap();
        let mut list = String::new();
        sofel_font::read::validate::sfnt(&sfnt, &mut |d| list.push_str(&format!("{d:?};")));
        h = h.str(&name).str(&list);
    }
    assert_eq!(h.0, I8_RECORDED);
}

// ------------------------------------------------------------------ I9

fn style_fonts() -> [(&'static str, Spec); 4] {
    let broken = |mac_style| HeadFields {
        magic: 0x1234_5678,
        mac_style,
        ..HeadFields::default()
    };
    let not_italic = os2(Os2Spec {
        fs_selection: 0x0040,
        ..Os2Spec::default()
    });
    [
        (
            "style: no OS/2, macStyle 0x63",
            Spec::with_head(broken(0x63)),
        ),
        (
            "style: no OS/2, macStyle 0x63, magic intact",
            Spec::with_head(HeadFields {
                mac_style: 0x63,
                ..HeadFields::default()
            }),
        ),
        (
            "style: OS/2 not italic, macStyle italic",
            Spec {
                os2: Some(not_italic.clone()),
                ..Spec::with_head(broken(2))
            },
        ),
        (
            "style: OS/2 not italic, macStyle italic, magic intact",
            Spec {
                os2: Some(not_italic),
                ..Spec::with_head(HeadFields {
                    mac_style: 2,
                    ..HeadFields::default()
                })
            },
        ),
    ]
}

fn style(data: &[u8]) -> [f32; 3] {
    let font = Font::new(data, 0).unwrap();
    let q = font
        .default_instance()
        .layout_queries(HbScale::unscaled(&font), 0, 0);
    [b"ital", b"wdth", b"wght"].map(|t| q.style_value(Tag::new(t)))
}

#[test]
fn adr0220_i9_failed_head_check_reads_mac_style_as_zero() {
    let [broken, intact, os2_broken, os2_intact] = style_fonts().map(|(_, s)| s.build());
    assert_eq!(style(&broken), [0.0, 100.0, 400.0]);
    // macStyle 0x63 has both condensed and extended; condensed wins.
    assert_eq!(style(&intact), [1.0, 75.0, 700.0]);
    assert_eq!(style(&os2_broken)[0], 0.0);
    assert_eq!(style(&os2_intact)[0], 1.0);
}

// ----------------------------------------------------------------- I10

/// A font with `indexToLocFormat` 1 and a long loca: glyph 1 is a
/// simple glyph with the box (10, 20, 300, 400); glyph 2 a composite of
/// glyph 1 with USE_MY_METRICS. Read as a short loca, every glyph is
/// empty.
fn glyf_font(broken: bool) -> Spec {
    let simple = Buf::new()
        .i16(1) // numberOfContours
        .i16(10)
        .i16(20)
        .i16(300)
        .i16(400)
        .u16(0) // endPtsOfContours[0]
        .u16(0) // instructionLength
        .u8(0x01) // flags: on curve, 16-bit coordinates
        .i16(10)
        .i16(20)
        .u8(0) // padding
        .done();
    let composite = Buf::new()
        .i16(-1)
        .i16(10)
        .i16(20)
        .i16(300)
        .i16(400)
        .u16(0x0201) // ARG_1_AND_2_ARE_WORDS | USE_MY_METRICS
        .u16(1)
        .i16(0)
        .i16(0)
        .u16(0) // padding
        .done();
    assert_eq!((simple.len(), composite.len()), (20, 20));
    let mut glyf = simple;
    glyf.extend_from_slice(&composite);
    let mut loca = Buf::new().u32(0).u32(0).u32(20);
    for _ in 3..=NUM_GLYPHS {
        loca = loca.u32(40);
    }
    Spec {
        glyf: Some((glyf, loca.done())),
        ..Spec::with_head(HeadFields {
            magic: if broken { 0x1234_5678 } else { 0x5F0F_3CF5 },
            loc_format: 1,
            ..HeadFields::default()
        })
    }
}

#[test]
fn adr0220_i10_failed_head_check_reads_loca_short_on_harfbuzz_path_only() {
    for broken in [false, true] {
        let data = glyf_font(broken).build();
        let font = Font::new(&data, 0).unwrap();
        let instance = font.default_instance();
        let extents = instance.glyf_extents(GlyphId(1)).unwrap();
        let scaled = HbScale::unscaled(&font)
            .glyf_extents(&font, GlyphId(1))
            .unwrap();
        assert_eq!(extents, scaled);
        if broken {
            // Short loca: four zero entries, every glyph empty.
            assert_eq!(extents.width, 0, "{extents:?}");
            assert_eq!(extents.height, 0, "{extents:?}");
        } else {
            assert_eq!(extents.width, 290, "{extents:?}");
            assert_eq!(extents.height, -380, "{extents:?}");
        }
        // FreeType's view reads the long loca either way: glyph 2 takes
        // its metrics from glyph 1.
        assert_eq!(
            instance.ft_metrics_glyph(GlyphId(2)),
            Some(GlyphId(1)),
            "{broken}"
        );
        assert_eq!(font.head().index_to_loc_format(), 1);
    }
}
