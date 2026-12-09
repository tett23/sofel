//! Small AAT tables at the boundaries of ADR 0192 (`feat`, `trak`,
//! `bsln`, `opbd`, `prop`, `lcar`, `just`, `mort`, `morx`, `kern`), in a font FreeType opens: the sample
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

/// An extended (`morx`) state table: `classes` classes, a format 8 class
/// lookup giving glyph 1 class 1, `states` states of zero entries, the
/// `entries` `(newState, flags, glyph offset bytes)`, and `tail` after
/// them, whose offset follows the header when it is given.
pub fn xstate(
    classes: u16,
    states: u16,
    entries: &[(u16, u16, &[u8])],
    tail: Option<&[u8]>,
) -> Vec<u8> {
    let header = if tail.is_some() { 20 } else { 16 };
    let class_table = header;
    let state_array = class_table + 8;
    let entry_table = state_array + u32::from(states) * u32::from(classes) * 2;
    let entry_size: usize = entries.iter().map(|e| 4 + e.2.len()).sum();
    let tail_at = entry_table + entry_size as u32;
    let mut b = Buf::new()
        .u32(u32::from(classes))
        .u32(class_table)
        .u32(state_array)
        .u32(entry_table);
    if tail.is_some() {
        b = b.u32(tail_at);
    }
    b = b.u16(8).u16(1).u16(1).u16(1);
    for _ in 0..u32::from(states) * u32::from(classes) {
        b = b.u16(0);
    }
    for (state, flags, offset) in entries {
        b = b.u16(*state).u16(*flags).bytes(offset);
    }
    if let Some(t) = tail {
        b = b.bytes(t);
    }
    b.done()
}

/// A `morx` table of one chain with one subtable of `kind`.
pub fn morx(version: u32, kind: u32, body: &[u8]) -> Vec<u8> {
    let subtable = 12 + body.len() as u32;
    Buf::new()
        .u32(version)
        .u32(1)
        .u32(1)
        .u32(16 + subtable)
        .u32(0)
        .u32(1)
        .u32(subtable)
        .u32(kind)
        .u32(1)
        .bytes(body)
        .done()
}

/// An insertion subtable of `morx` whose one entry inserts nothing.
pub fn morx_insertion() -> Vec<u8> {
    xstate(4, 2, &[(0, 0, &[0xFF, 0xFF, 0xFF, 0xFF])], Some(&[0, 2]))
}

/// A rearrangement subtable of `morx` whose one entry has `flags`.
pub fn morx_rearrangement(flags: u16) -> Vec<u8> {
    xstate(4, 2, &[(0, flags, &[])], None)
}

/// A `mort` table of one chain with one rearrangement subtable: class 1
/// for glyphs 1 and 2, two states, one entry.
pub fn mort(version: u32) -> Vec<u8> {
    let state = Buf::new()
        .u16(4)
        .u16(8)
        .u16(14)
        .u16(22)
        .u16(1)
        .u16(2)
        .u8(1)
        .u8(1)
        .bytes(&[0; 8])
        .u16(14)
        .u16(0)
        .done();
    let subtable = 8 + state.len() as u16;
    Buf::new()
        .u32(version)
        .u32(1)
        .u32(1)
        .u32(12 + u32::from(subtable))
        .u16(0)
        .u16(1)
        .u16(subtable)
        .u16(0)
        .u32(1)
        .bytes(&state)
        .done()
}

/// A classic `kern` table with one format 0 subtable of `pairs`, whose
/// binary search header has `search_range`.
pub fn kern0(pairs: &[(u16, u16, i16)], search_range: u16) -> Vec<u8> {
    let n = pairs.len() as u16;
    let selector = if n == 0 {
        0
    } else {
        15 - n.leading_zeros() as u16
    };
    let shift = if n == 0 { 0 } else { n * 6 - search_range };
    let mut b = Buf::new()
        .u16(0)
        .u16(1)
        .u16(0)
        .u16(14 + 6 * n)
        .u16(0x0001)
        .u16(n)
        .u16(search_range)
        .u16(selector)
        .u16(shift);
    for (l, r, v) in pairs {
        b = b.u16(*l).u16(*r).i16(*v);
    }
    b.done()
}

/// A `just` table without justification data.
pub fn just(format: u16) -> Vec<u8> {
    Buf::new().u32(0x0001_0000).u16(format).u16(0).u16(0).done()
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
        ("just-version-1", b"just", just(0)),
        ("just-format-1", b"just", just(1)),
        ("mort-rearrangement", b"mort", mort(0x0001_0000)),
        ("mort-version-2", b"mort", mort(0x0002_0000)),
        (
            "morx-subtable-type-5",
            b"morx",
            morx(0x0002_0000, 5, &morx_insertion()),
        ),
        (
            "morx-subtable-type-6",
            b"morx",
            morx(0x0002_0000, 6, &morx_insertion()),
        ),
        (
            "morx-version-3",
            b"morx",
            morx(0x0003_0000, 5, &morx_insertion()),
        ),
        (
            "morx-reserved-flags",
            b"morx",
            morx(0x0002_0000, 0, &morx_rearrangement(0x0010)),
        ),
        (
            "kern-format-0",
            b"kern",
            kern0(&[(1, 2, -10), (1, 3, -20)], 12),
        ),
        (
            "kern-format-0-unsorted",
            b"kern",
            kern0(&[(1, 3, -10), (1, 2, -20)], 12),
        ),
        ("kern-format-0-empty-search", b"kern", kern0(&[], 6)),
    ]
}
