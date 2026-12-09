//! Small AAT tables at the boundaries of ADR 0192 (`feat`, `trak`,
//! `bsln`, `opbd`, `prop`, `lcar`), in a font FreeType opens: the sample
//! tables, 28 glyphs whose glyph 1 has 3 points, and a `name` table with
//! IDs 256 and 257. The `sofel-read` tests validate them; the gxvalid
//! conformance test also runs them through `ft-dump --gxvalid`.

#![allow(
    dead_code,
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use super::build::{self, Buf, Pt};

/// The number of glyphs of [`font`].
pub const GLYPHS: u16 = 28;

/// A font with the sample tables and `table` under `tag`.
pub fn font(tag: &'static [u8; 4], table: Vec<u8>) -> Vec<u8> {
    let mut tables = build::sample_tables();
    let mut glyphs = vec![Vec::new(); usize::from(GLYPHS)];
    glyphs[1] = build::simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(100, 0), Pt::On(0, 100)]],
        false,
        &[],
    );
    let (glyf, loca) = build::glyf_loca(&glyphs, false);
    tables.push((b"glyf", glyf));
    tables.push((b"loca", loca));
    tables.push((
        b"name",
        build::name(
            0,
            &[(1, 0, 0, 256, b"Track"), (1, 0, 0, 257, b"Setting")],
            &[],
        ),
    ));
    tables.push((tag, table));
    tables.sort_by_key(|(t, _)| **t);
    build::sfnt(&tables)
}

/// A lookup of format 6 with `(glyph, value)` units and an end marker.
pub fn lookup6(units: &[(u16, u16)]) -> Vec<u8> {
    let n = units.len() as u16;
    let selector = if n == 0 {
        0
    } else {
        15 - n.leading_zeros() as u16
    };
    let range = if n == 0 { 0 } else { 4u16 << selector };
    let shift = if n == 0 { 0 } else { n * 4 - range };
    let mut b = Buf::new()
        .u16(6)
        .u16(4)
        .u16(n)
        .u16(range)
        .u16(selector)
        .u16(shift);
    for (g, v) in units {
        b = b.u16(*g).u16(*v);
    }
    b.u16(0xFFFF).u16(0).done()
}

/// A lookup of format 2 with `(last, first, value)` segments.
pub fn lookup2(segments: &[(u16, u16, u16)]) -> Vec<u8> {
    let n = segments.len() as u16;
    let selector = if n == 0 {
        0
    } else {
        15 - n.leading_zeros() as u16
    };
    let range = if n == 0 { 0 } else { 6u16 << selector };
    let shift = if n == 0 { 0 } else { n * 6 - range };
    let mut b = Buf::new()
        .u16(2)
        .u16(6)
        .u16(n)
        .u16(range)
        .u16(selector)
        .u16(shift);
    for (l, f, v) in segments {
        b = b.u16(*l).u16(*f).u16(*v);
    }
    b.u16(0xFFFF).u16(0xFFFF).u16(0).done()
}

/// A `feat` table with one feature of two settings.
pub fn feat(version: u32, feature: u16, flags: u16, settings: [u16; 2]) -> Vec<u8> {
    Buf::new()
        .u32(version)
        .u16(1)
        .u16(0)
        .u32(0)
        .u16(feature)
        .u16(2)
        .u32(24)
        .u16(flags)
        .u16(256)
        .u16(settings[0])
        .u16(257)
        .u16(settings[1])
        .u16(257)
        .done()
}

/// A `trak` table with one horizontal track of two sizes.
pub fn trak(format: u16) -> Vec<u8> {
    // Header 12, trackData header 8 at 12, one track 8 at 20, sizes 8 at
    // 28, values 4 at 36.
    Buf::new()
        .u32(0x0001_0000)
        .u16(format)
        .u16(12)
        .u16(0)
        .u16(0)
        .u16(1)
        .u16(2)
        .u32(28)
        .i32(0)
        .u16(256)
        .u16(36)
        .i32(12 << 16)
        .i32(24 << 16)
        .i16(0)
        .i16(-10)
        .done()
}

/// A `bsln` table of format 0 or 2 (standard glyph 1) with the given
/// default baseline; baselines past the first `points` are empty.
pub fn bsln(format: u16, default: u16, points: &[u16]) -> Vec<u8> {
    let mut b = Buf::new().u32(0x0001_0000).u16(format).u16(default);
    if format >= 2 {
        b = b.u16(1);
    }
    for i in 0..32 {
        b = b.u16(if format >= 2 {
            points.get(i).copied().unwrap_or(0xFFFF)
        } else {
            i as u16 * 10
        });
    }
    b.done()
}

/// A `prop` table of format 1 with a format 6 lookup.
pub fn prop(units: &[(u16, u16)]) -> Vec<u8> {
    Buf::new()
        .u32(0x0002_0000)
        .u16(1)
        .u16(0)
        .bytes(&lookup6(units))
        .done()
}

/// An `opbd` table of format 0 whose glyph 1 has four distances after
/// the lookup.
pub fn opbd() -> Vec<u8> {
    let lookup = lookup6(&[(1, 0)]);
    let values = 6 + lookup.len() as u16;
    let lookup = lookup6(&[(1, values)]);
    Buf::new()
        .u32(0x0001_0000)
        .u16(0)
        .bytes(&lookup)
        .i16(-5)
        .i16(0)
        .i16(5)
        .i16(0)
        .done()
}

/// An `lcar` table of format 1 whose glyph 1 has one caret at `point`.
pub fn lcar(point: u16) -> Vec<u8> {
    let lookup = lookup6(&[(1, 0)]);
    let values = 6 + lookup.len() as u16;
    let lookup = lookup6(&[(1, values)]);
    Buf::new()
        .u32(0x0001_0000)
        .u16(1)
        .bytes(&lookup)
        .u16(1)
        .u16(point)
        .done()
}

/// `(name, tag, table)` of every case.
pub fn cases() -> Vec<(&'static str, &'static [u8; 4], Vec<u8>)> {
    let g = GLYPHS;
    vec![
        (
            "feat-version-1",
            b"feat",
            feat(0x0001_0000, 6, 0x8000, [1, 3]),
        ),
        (
            "feat-version-2",
            b"feat",
            feat(0x0002_0000, 6, 0x8000, [1, 3]),
        ),
        (
            "feat-exclusive-even-setting",
            b"feat",
            feat(0x0001_0000, 6, 0x8000, [0, 1]),
        ),
        ("trak-format-0", b"trak", trak(0)),
        ("trak-format-1", b"trak", trak(1)),
        ("bsln-default-31", b"bsln", bsln(0, 31, &[])),
        ("bsln-default-32", b"bsln", bsln(0, 32, &[])),
        ("bsln-control-point-2", b"bsln", bsln(2, 0, &[2])),
        ("bsln-control-point-3", b"bsln", bsln(2, 0, &[3])),
        ("prop-glyph-count", b"prop", prop(&[(g, 0)])),
        ("prop-glyph-count-plus-1", b"prop", prop(&[(g + 1, 0)])),
        ("prop-glyph-ffff", b"prop", prop(&[(0xFFFF, 0)])),
        ("prop-floater", b"prop", prop(&[(1, 0x8000)])),
        ("prop-reserved", b"prop", prop(&[(1, 0x0020)])),
        ("opbd-format-0", b"opbd", opbd()),
        ("lcar-control-point-2", b"lcar", lcar(2)),
        ("lcar-control-point-3", b"lcar", lcar(3)),
    ]
}
