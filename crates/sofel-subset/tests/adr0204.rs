//! Root ADR 0204 I1, I2 and I4: a header (hhea, vhea, HHEA, VHEA) whose
//! major version is not 1 or that is shorter than its fixed size is
//! dropped with its metrics table, as HarfBuzz's `subset_update_header`
//! does, and the subset succeeds with every other table.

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
use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::sfnt::Sfnt;
use sofel_subset::{Input, SetKind, subset};

/// sample_tables() with vhea and vmtx (shaped as hhea and hmtx) and the
/// wide HHEA and HMTX, then `change` applied to the table `tag`.
fn font(tag: &[u8; 4], change: impl Fn(&mut Vec<u8>)) -> Vec<u8> {
    let long: Vec<(u16, i16)> = (0..20).map(|g| (900 + g as u16, g as i16)).collect();
    let lsbs: Vec<i16> = (20..28).map(|g| -(g as i16)).collect();
    let mut tables = sample_tables();
    tables.push((b"vhea", hhea(20)));
    tables.push((b"vmtx", hmtx(&long, &lsbs)));
    tables.push((b"HHEA", hhea_wide(20)));
    tables.push((b"HMTX", hmtx(&long, &lsbs)));
    for (t, body) in &mut tables {
        if *t == tag {
            change(body);
        }
    }
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

fn major(v: u16) -> impl Fn(&mut Vec<u8>) {
    move |b: &mut Vec<u8>| b[0..2].copy_from_slice(&v.to_be_bytes())
}

fn truncate(len: usize) -> impl Fn(&mut Vec<u8>) {
    move |b: &mut Vec<u8>| b.truncate(len)
}

fn tags(out: &[u8]) -> Vec<Tag> {
    let s = Sfnt::new(out).unwrap();
    s.records().map(|r| r.tag).collect()
}

fn run(data: &[u8], glyphs: (u32, u32)) -> Vec<u8> {
    let input = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(glyphs.0, glyphs.1));
    subset(&Font::new(data, 0).unwrap(), &input).unwrap()
}

const ALL: [&[u8; 4]; 9] = [
    b"HHEA", b"HMTX", b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"vhea", b"vmtx",
];

#[test]
fn adr0204_i1_i2_invalid_header_drops_it_with_its_metrics() {
    let cases: Vec<(&[u8; 4], &[u8; 4], Box<dyn Fn(&mut Vec<u8>)>, &str)> = vec![
        (b"hhea", b"hmtx", Box::new(major(0)), "hhea major 0"),
        (b"hhea", b"hmtx", Box::new(major(2)), "hhea major 2"),
        (
            b"hhea",
            b"hmtx",
            Box::new(major(0xFFFF)),
            "hhea major 0xFFFF",
        ),
        (b"hhea", b"hmtx", Box::new(truncate(35)), "hhea 35 bytes"),
        (b"vhea", b"vmtx", Box::new(major(0)), "vhea major 0"),
        (b"vhea", b"vmtx", Box::new(truncate(35)), "vhea 35 bytes"),
        (b"HHEA", b"HMTX", Box::new(truncate(37)), "HHEA 37 bytes"),
        (b"HHEA", b"HMTX", Box::new(major(2)), "HHEA major 2"),
    ];
    for (header, metrics, change, what) in cases {
        let data = font(header, change);
        for glyphs in [(0, 27), (0, 1)] {
            let out = tags(&run(&data, glyphs));
            let want: Vec<Tag> = ALL
                .iter()
                .filter(|t| **t != header && **t != metrics)
                .map(|t| Tag::new(t))
                .collect();
            assert_eq!(out, want, "{what} {glyphs:?}");
        }
    }
}

#[test]
fn adr0204_i4_valid_header_is_unchanged() {
    let exact = font(b"hhea", |_| {});
    let all: Vec<Tag> = ALL.iter().map(|t| Tag::new(t)).collect();
    let reference = run(&exact, (0, 27));
    assert_eq!(tags(&reference), all);
    // The minor version is not checked: the output keeps the header and
    // differs only in that field.
    let minor = font(b"hhea", |b| b[2..4].copy_from_slice(&1u16.to_be_bytes()));
    let out = run(&minor, (0, 27));
    assert_eq!(tags(&out), all);
    let hhea = |o: &[u8]| {
        Sfnt::new(o)
            .unwrap()
            .table(Tag::new(b"hhea"))
            .unwrap()
            .to_vec()
    };
    let (a, b) = (hhea(&reference), hhea(&out));
    assert_eq!(a.len(), 36);
    assert_eq!((&a[..2], &a[4..]), (&b[..2], &b[4..]));
    assert_eq!(&b[2..4], &[0, 1]);
}
