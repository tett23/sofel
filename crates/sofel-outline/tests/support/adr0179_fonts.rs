//! The inputs of root ADR 0179: glyf and CFF fonts whose point counts,
//! components, chain depths and charstrings sit at the outline limits.
//!
//! Shared by the `sofel-outline` unit tests and the `sofel-conformance`
//! tests. It names `std` explicitly so that it also builds inside the
//! `no_std` `sofel-outline` crate.

#![allow(
    dead_code,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing
)]

use std::vec;
use std::vec::Vec;

/// FreeType's `FT_OUTLINE_POINTS_MAX`.
pub const MAX_POINTS: usize = 65535;
/// HarfBuzz's `HB_MAX_GRAPH_EDGE_COUNT` for glyf.
pub const MAX_EDGES: usize = 16384;

fn u16be(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn u32be(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn sfnt(version: u32, mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    tables.sort_by_key(|t| t.0);
    let n = tables.len() as u16;
    let mut power = 1u16;
    let mut selector = 0u16;
    while power * 2 <= n {
        power *= 2;
        selector += 1;
    }
    let mut out = Vec::new();
    u32be(&mut out, version);
    u16be(&mut out, n);
    u16be(&mut out, power * 16);
    u16be(&mut out, selector);
    u16be(&mut out, n * 16 - power * 16);
    let mut offset = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in &tables {
        out.extend_from_slice(tag);
        let sum = data
            .chunks(4)
            .map(|c| {
                let mut word = [0u8; 4];
                word[..c.len()].copy_from_slice(c);
                u32::from_be_bytes(word)
            })
            .fold(0u32, u32::wrapping_add);
        u32be(&mut out, sum);
        u32be(&mut out, offset as u32);
        u32be(&mut out, data.len() as u32);
        body.extend_from_slice(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        offset = 12 + 16 * tables.len() + body.len();
    }
    out.extend_from_slice(&body);
    out
}

fn head() -> Vec<u8> {
    let mut out = Vec::new();
    u32be(&mut out, 0x0001_0000);
    u32be(&mut out, 0x0001_0000);
    u32be(&mut out, 0);
    u32be(&mut out, 0x5F0F_3CF5);
    u16be(&mut out, 0);
    u16be(&mut out, 1000);
    out.extend_from_slice(&[0; 16]);
    out.extend_from_slice(&[0; 8]);
    u16be(&mut out, 0);
    u16be(&mut out, 8);
    u16be(&mut out, 2);
    u16be(&mut out, 1);
    u16be(&mut out, 0);
    out
}

fn hhea(num_glyphs: u16) -> Vec<u8> {
    let mut out = Vec::new();
    u32be(&mut out, 0x0001_0000);
    for v in [
        800u16,
        (-200i16) as u16,
        0,
        500,
        0,
        0,
        100,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        u16be(&mut out, v);
    }
    u16be(&mut out, 0);
    u16be(&mut out, num_glyphs);
    out
}

fn hmtx(num_glyphs: u16) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..num_glyphs {
        u16be(&mut out, 500);
        u16be(&mut out, 0);
    }
    out
}

fn maxp(num_glyphs: u16) -> Vec<u8> {
    let mut out = Vec::new();
    u32be(&mut out, 0x0000_5000);
    u16be(&mut out, num_glyphs);
    out
}

// ---------------------------------------------------------------- glyf

/// A simple glyph whose contours have `counts` points, all at (0, 0).
pub fn simple(counts: &[usize]) -> Vec<u8> {
    let mut out = Vec::new();
    u16be(&mut out, counts.len() as u16);
    out.extend_from_slice(&[0; 8]);
    let mut end = 0usize;
    for &count in counts {
        end += count;
        u16be(&mut out, (end - 1) as u16);
    }
    u16be(&mut out, 0);
    // ON_CURVE | X_SAME | Y_SAME, repeated.
    let mut left = end;
    while left > 0 {
        let run = left.min(256);
        if run == 1 {
            out.push(0x31);
        } else {
            out.extend_from_slice(&[0x39, (run - 1) as u8]);
        }
        left -= run;
    }
    out
}

/// The triangle (0, 0), (100, 0), (0, 100).
pub fn triangle() -> Vec<u8> {
    let mut out = Vec::new();
    u16be(&mut out, 1);
    for v in [0u16, 0, 100, 100, 2, 0] {
        u16be(&mut out, v);
    }
    out.extend_from_slice(&[0x31, 0x33, 0x27, 100, 100, 100]);
    out
}

/// A composite glyph of `components` at offset (0, 0).
pub fn composite(components: &[u16]) -> Vec<u8> {
    let mut out = Vec::new();
    u16be(&mut out, 0xFFFF);
    out.extend_from_slice(&[0; 8]);
    for (i, &glyph) in components.iter().enumerate() {
        let more = if i + 1 < components.len() { 0x20 } else { 0 };
        u16be(&mut out, 0x0002 | more);
        u16be(&mut out, glyph);
        out.extend_from_slice(&[0, 0]);
    }
    out
}

/// A TrueType font of `glyphs` (an empty vector is a glyph without data).
pub fn glyf_font(glyphs: &[Vec<u8>]) -> Vec<u8> {
    let n = glyphs.len() as u16;
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in glyphs {
        u32be(&mut loca, glyf.len() as u32);
        glyf.extend_from_slice(g);
        while glyf.len() % 4 != 0 {
            glyf.push(0);
        }
    }
    u32be(&mut loca, glyf.len() as u32);
    sfnt(
        0x0001_0000,
        vec![
            (*b"glyf", glyf),
            (*b"head", head()),
            (*b"hhea", hhea(n)),
            (*b"hmtx", hmtx(n)),
            (*b"loca", loca),
            (*b"maxp", maxp(n)),
        ],
    )
}

/// Glyph 1 refers to glyph 2 twice, glyph 2 to glyph 3 twice, and so on
/// `depth` times; the leaf is a triangle, or a glyph without points when
/// `empty_leaf` holds. The audit's comp-D and compE-D.
pub fn chain(depth: usize, empty_leaf: bool) -> Vec<u8> {
    let mut glyphs = vec![Vec::new()];
    for i in 0..depth {
        let next = (i + 2) as u16;
        glyphs.push(composite(&[next, next]));
    }
    glyphs.push(if empty_leaf { Vec::new() } else { triangle() });
    glyf_font(&glyphs)
}

/// Glyph 1 refers to glyph 2 twice and to glyph 3 (no points) `extra`
/// times; glyph 2 is a doubling chain of depth 12 over glyph 3, so glyph
/// 1 follows `2 + 2 * 8190 + extra` component edges.
pub fn chain_edges(extra: usize) -> Vec<u8> {
    let leaf = 2 + 12;
    let mut root = vec![2u16, 2];
    root.extend(core::iter::repeat_n(leaf as u16, extra));
    let mut glyphs = vec![Vec::new(), composite(&root)];
    for i in 0..12 {
        let next = (i + 3) as u16;
        glyphs.push(composite(&[next, next]));
    }
    glyphs.push(Vec::new());
    glyf_font(&glyphs)
}

/// Glyph 1 refers to glyph 2 (no points) `edges` times.
pub fn flat_edges(edges: usize) -> Vec<u8> {
    let components = vec![2u16; edges];
    glyf_font(&[Vec::new(), composite(&components), Vec::new()])
}

// ---------------------------------------------------------------- CFF

fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    u16be(&mut out, items.len() as u16);
    if items.is_empty() {
        return out;
    }
    out.push(4);
    let mut offset = 1u32;
    u32be(&mut out, offset);
    for item in items {
        offset += item.len() as u32;
        u32be(&mut out, offset);
    }
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

fn dict_int5(out: &mut Vec<u8>, v: i32) {
    out.push(29);
    out.extend_from_slice(&v.to_be_bytes());
}

/// A Type 2 charstring operand.
pub fn int(out: &mut Vec<u8>, v: i32) {
    match v {
        -107..=107 => out.push((v + 139) as u8),
        108..=1131 => {
            let w = v - 108;
            out.extend_from_slice(&[(w / 256 + 247) as u8, (w % 256) as u8]);
        }
        -1131..=-108 => {
            let w = -v - 108;
            out.extend_from_slice(&[(w / 256 + 251) as u8, (w % 256) as u8]);
        }
        _ => {
            out.push(28);
            out.extend_from_slice(&(v as i16).to_be_bytes());
        }
    }
}

const RLINETO: u8 = 5;
const CALLGSUBR: u8 = 29;
const RETURN: u8 = 11;
const ENDCHAR: u8 = 14;
const RMOVETO: u8 = 21;

/// A CFF table of `charstrings` (glyph 0 is `.notdef`, an `endchar`) and
/// global subroutines `gsubrs`.
pub fn cff(charstrings: &[Vec<u8>], gsubrs: &[Vec<u8>]) -> Vec<u8> {
    let mut all = vec![vec![ENDCHAR]];
    all.extend_from_slice(charstrings);
    let private = vec![139, 20]; // defaultWidthX 0
    let name = index(&[b"Test".to_vec()]);
    let top_len = 5 + 1 + 5 + 5 + 1;
    let top_index_len = 2 + 1 + 8 + top_len;
    let strings = index(&[]);
    let gsubr = index(gsubrs);
    let char_strings_at = 4 + name.len() + top_index_len + strings.len() + gsubr.len();
    let char_strings = index(&all);
    let private_at = char_strings_at + char_strings.len();
    let mut top = Vec::new();
    dict_int5(&mut top, char_strings_at as i32);
    top.push(17);
    dict_int5(&mut top, private.len() as i32);
    dict_int5(&mut top, private_at as i32);
    top.push(18);
    let mut out = vec![1, 0, 4, 4];
    out.extend(name);
    out.extend(index(&[top]));
    out.extend(strings);
    out.extend(gsubr);
    out.extend(char_strings);
    out.extend(private);
    out
}

/// An OpenType font whose `CFF ` table has `charstrings` after `.notdef`.
pub fn cff_font(charstrings: &[Vec<u8>], gsubrs: &[Vec<u8>]) -> Vec<u8> {
    let n = (charstrings.len() + 1) as u16;
    sfnt(
        u32::from_be_bytes(*b"OTTO"),
        vec![
            (*b"CFF ", cff(charstrings, gsubrs)),
            (*b"head", head()),
            (*b"hhea", hhea(n)),
            (*b"hmtx", hmtx(n)),
            (*b"maxp", maxp(n)),
        ],
    )
}

/// `rlineto` operators for `deltas`, at most 24 pairs each.
fn lines(out: &mut Vec<u8>, deltas: &[(i32, i32)]) {
    for chunk in deltas.chunks(24) {
        for &(dx, dy) in chunk {
            int(out, dx);
            int(out, dy);
        }
        out.push(RLINETO);
    }
}

/// One contour of a start point and `lines` lines that go right and back
/// left; with an even count the last point is the start point, so the
/// closing line is empty and FreeType's loader holds `lines + 1` points
/// at most.
pub fn cff_points(lines_count: usize) -> Vec<u8> {
    let mut out = Vec::new();
    int(&mut out, 0);
    int(&mut out, 0);
    out.push(RMOVETO);
    let deltas: Vec<(i32, i32)> = (0..lines_count)
        .map(|i| if i % 2 == 0 { (1, 0) } else { (-1, 0) })
        .collect();
    lines(&mut out, &deltas);
    out.push(ENDCHAR);
    out
}

/// `contours` contours of a move and one line each.
pub fn cff_contours(contours: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 0..contours {
        int(&mut out, -1);
        int(&mut out, if i % 2 == 0 { 1 } else { -1 });
        out.push(RMOVETO);
        int(&mut out, 1);
        int(&mut out, 0);
        out.push(RLINETO);
    }
    out.push(ENDCHAR);
    out
}

/// cff-D4-K8: the charstring calls global subroutine 0; subroutines 0 to
/// 3 each call the next one 8 times, and subroutine 4 holds 50 `rlineto`
/// of 48 operands.
pub fn cff_d4_k8() -> Vec<u8> {
    let bias = 107;
    let mut gsubrs = Vec::new();
    for level in 0..4 {
        let mut s = Vec::new();
        for _ in 0..8 {
            int(&mut s, level + 1 - bias);
            s.push(CALLGSUBR);
        }
        s.push(RETURN);
        gsubrs.push(s);
    }
    let mut leaf = Vec::new();
    let deltas: Vec<(i32, i32)> = (0..50 * 24)
        .map(|i| if i % 2 == 0 { (1, 1) } else { (-1, -1) })
        .collect();
    lines(&mut leaf, &deltas);
    leaf.push(RETURN);
    gsubrs.push(leaf);
    let mut main = Vec::new();
    int(&mut main, 0);
    int(&mut main, 0);
    main.push(RMOVETO);
    int(&mut main, -bias);
    main.push(CALLGSUBR);
    main.push(ENDCHAR);
    cff_font(&[main], &gsubrs)
}
