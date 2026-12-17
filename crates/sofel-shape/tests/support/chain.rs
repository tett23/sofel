//! Shared OpenType context and chained-context table builders for ADR 0242 tests.

#![allow(
    dead_code,
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]

use crate::support::coverage;

pub fn u16be(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

/// A simple `SequenceRule` or `ClassSequenceRule`: `input` after the first glyph/class,
/// and `(sequence_index, lookup_index)` records.
pub fn simple_rule(input: &[u16], records: &[(u16, u16)]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(u16be(input.len() as u16 + 1));
    b.extend(u16be(records.len() as u16));
    input.iter().for_each(|&g| b.extend(u16be(g)));
    for &(seq, lkp) in records {
        b.extend(u16be(seq));
        b.extend(u16be(lkp));
    }
    b
}

/// A `ChainedSequenceRule` or `ChainedClassSequenceRule`.
pub fn chain_rule(
    backtrack: &[u16],
    input: &[u16],
    lookahead: &[u16],
    records: &[(u16, u16)],
) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(u16be(backtrack.len() as u16));
    backtrack.iter().for_each(|&g| b.extend(u16be(g)));
    b.extend(u16be(input.len() as u16 + 1));
    input.iter().for_each(|&g| b.extend(u16be(g)));
    b.extend(u16be(lookahead.len() as u16));
    lookahead.iter().for_each(|&g| b.extend(u16be(g)));
    b.extend(u16be(records.len() as u16));
    for &(seq, lkp) in records {
        b.extend(u16be(seq));
        b.extend(u16be(lkp));
    }
    b
}

/// A `RuleSet` or `ChainRuleSet` from rule byte blobs (`None` for a null offset).
pub fn rule_set(records: &[Option<Vec<u8>>]) -> Vec<u8> {
    let header = 2 + 2 * records.len();
    let mut body = Vec::new();
    let mut b = Vec::new();
    b.extend(u16be(records.len() as u16));
    for r in records {
        match r {
            Some(bytes) => {
                b.extend(u16be((header + body.len()) as u16));
                body.extend_from_slice(bytes);
            }
            None => b.extend(u16be(0)),
        }
    }
    b.extend(body);
    b
}

/// ClassDef format 2 from `(first, last, class)` ranges.
pub fn class_def(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(u16be(2));
    b.extend(u16be(ranges.len() as u16));
    for &(first, last, class) in ranges {
        b.extend(u16be(first));
        b.extend(u16be(last));
        b.extend(u16be(class));
    }
    b
}

/// `SequenceContextFormat1` referencing `set_indices` (indices into `unique_sets`).
pub fn context_glyphs(
    glyphs: &[u16],
    unique_sets: &[Vec<u8>],
    set_indices: &[Option<usize>],
) -> Vec<u8> {
    let header = 6 + 2 * set_indices.len();
    let cov = coverage(glyphs);
    let mut body = Vec::new();
    let cov_off = header;
    body.extend_from_slice(&cov);
    let mut set_offsets = Vec::with_capacity(unique_sets.len());
    for s in unique_sets {
        set_offsets.push((header + body.len()) as u16);
        body.extend_from_slice(s);
    }
    let mut b = Vec::new();
    b.extend(u16be(1));
    b.extend(u16be(cov_off as u16));
    b.extend(u16be(set_indices.len() as u16));
    for idx in set_indices {
        b.extend(u16be(idx.map_or(0, |i| set_offsets[i])));
    }
    b.extend(body);
    b
}

/// `SequenceContextFormat2`.
pub fn context_classes(glyphs: &[u16], classes: &[u8], sets: &[Option<Vec<u8>>]) -> Vec<u8> {
    let header = 8 + 2 * sets.len();
    let cov = coverage(glyphs);
    let mut body = Vec::new();
    let cov_off = header;
    body.extend_from_slice(&cov);
    let cls_off = header + body.len();
    body.extend_from_slice(classes);
    let mut offsets = Vec::new();
    for s in sets {
        offsets.push(match s {
            Some(bytes) => {
                let at = header + body.len();
                body.extend_from_slice(bytes);
                at as u16
            }
            None => 0,
        });
    }
    let mut b = Vec::new();
    b.extend(u16be(2));
    b.extend(u16be(cov_off as u16));
    b.extend(u16be(cls_off as u16));
    b.extend(u16be(sets.len() as u16));
    offsets.iter().for_each(|&o| b.extend(u16be(o)));
    b.extend(body);
    b
}

/// `SequenceContextFormat3`.
pub fn context_coverages(glyph_lists: &[&[u16]], records: &[(u16, u16)]) -> Vec<u8> {
    let header = 6 + 2 * glyph_lists.len() + 4 * records.len();
    let mut body = Vec::new();
    let mut offsets = Vec::new();
    for list in glyph_lists {
        offsets.push((header + body.len()) as u16);
        body.extend_from_slice(&coverage(list));
    }
    let mut b = Vec::new();
    b.extend(u16be(3));
    b.extend(u16be(glyph_lists.len() as u16));
    b.extend(u16be(records.len() as u16));
    offsets.iter().for_each(|&o| b.extend(u16be(o)));
    for &(seq, lkp) in records {
        b.extend(u16be(seq));
        b.extend(u16be(lkp));
    }
    b.extend(body);
    b
}

/// `ChainedSequenceContextFormat1` referencing `set_indices` (indices into `unique_sets`).
pub fn chain_glyphs(
    glyphs: &[u16],
    unique_sets: &[Vec<u8>],
    set_indices: &[Option<usize>],
) -> Vec<u8> {
    let header = 6 + 2 * set_indices.len();
    let cov = coverage(glyphs);
    let mut body = Vec::new();
    let cov_off = header;
    body.extend_from_slice(&cov);
    let mut set_offsets = Vec::with_capacity(unique_sets.len());
    for s in unique_sets {
        set_offsets.push((header + body.len()) as u16);
        body.extend_from_slice(s);
    }
    let mut b = Vec::new();
    b.extend(u16be(1));
    b.extend(u16be(cov_off as u16));
    b.extend(u16be(set_indices.len() as u16));
    for idx in set_indices {
        b.extend(u16be(idx.map_or(0, |i| set_offsets[i])));
    }
    b.extend(body);
    b
}

/// `ChainedSequenceContextFormat2`.
pub fn chain_classes(glyphs: &[u16], classes: &[u8], sets: &[Option<Vec<u8>>]) -> Vec<u8> {
    let header = 12 + 2 * sets.len();
    let cov = coverage(glyphs);
    let mut body = Vec::new();
    let cov_off = header;
    body.extend_from_slice(&cov);
    let cls_off = header + body.len();
    body.extend_from_slice(classes);
    let mut offsets = Vec::new();
    for s in sets {
        offsets.push(match s {
            Some(bytes) => {
                let at = header + body.len();
                body.extend_from_slice(bytes);
                at as u16
            }
            None => 0,
        });
    }
    let mut b = Vec::new();
    b.extend(u16be(2));
    b.extend(u16be(cov_off as u16));
    for _ in 0..3 {
        b.extend(u16be(cls_off as u16));
    }
    b.extend(u16be(sets.len() as u16));
    offsets.iter().for_each(|&o| b.extend(u16be(o)));
    b.extend(body);
    b
}
