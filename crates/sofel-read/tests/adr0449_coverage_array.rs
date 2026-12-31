//! Integration tests for ADR 0449 I1:
//! - CoverageArray::get with width 2 (format 3) and width 3 (format 6),
//!   null offsets, valid tables, and out-of-bounds/truncated errors.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

use sofel_read::{GlyphId, ReadError, layout::SequenceContext};

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_u24(out: &mut Vec<u8>, v: u32) {
    let b = v.to_be_bytes();
    out.extend_from_slice(&[b[1], b[2], b[3]]);
}

fn cov1(glyphs: &[u16]) -> Vec<u8> {
    let mut b = Vec::new();
    push_u16(&mut b, 1);
    push_u16(&mut b, glyphs.len() as u16);
    for &g in glyphs {
        push_u16(&mut b, g);
    }
    b
}

#[test]
fn adr0449_i1_coverage_array_width2_width3_and_oob() {
    // SequenceContext Format 3 (width = 2): 3 coverages, middle is null (0), 0 lookups.
    let c0 = cov1(&[5, 10]);
    let c2 = cov1(&[20]);
    let header_len = 2 + 2 + 2 + 3 * 2;
    let off0 = header_len as u16;
    let off2 = (header_len + c0.len()) as u16;
    let mut fmt3 = Vec::new();
    push_u16(&mut fmt3, 3);
    push_u16(&mut fmt3, 3);
    push_u16(&mut fmt3, 0);
    push_u16(&mut fmt3, off0);
    push_u16(&mut fmt3, 0);
    push_u16(&mut fmt3, off2);
    fmt3.extend_from_slice(&c0);
    fmt3.extend_from_slice(&c2);

    let seq3 = SequenceContext::new(&fmt3).unwrap();
    assert!(matches!(seq3, SequenceContext::Coverages { .. }));
    if let SequenceContext::Coverages { coverages, .. } = seq3 {
        assert_eq!(coverages.width(), 2);
        assert_eq!(coverages.len(), 3);
        assert_eq!(coverages.get(0).unwrap().unwrap().get(GlyphId(10)), Some(1));
        assert!(coverages.get(1).unwrap().is_none());
        assert_eq!(coverages.get(2).unwrap().unwrap().get(GlyphId(20)), Some(0));
        assert_eq!(coverages.get(3).unwrap_err(), ReadError::OutOfBounds);
    }

    // SequenceContext Format 6 (width = 3): 2 coverages, 0 lookups.
    let header6_len = 2 + 2 + 2 + 2 * 3;
    let off6_0 = header6_len as u32;
    let off6_1 = (header6_len + c0.len()) as u32;
    let mut fmt6 = Vec::new();
    push_u16(&mut fmt6, 6);
    push_u16(&mut fmt6, 2);
    push_u16(&mut fmt6, 0);
    push_u24(&mut fmt6, off6_0);
    push_u24(&mut fmt6, off6_1);
    fmt6.extend_from_slice(&c0);
    fmt6.extend_from_slice(&c2);

    let seq6 = SequenceContext::new(&fmt6).unwrap();
    assert!(matches!(seq6, SequenceContext::Coverages { .. }));
    if let SequenceContext::Coverages {
        coverages: covs6, ..
    } = seq6
    {
        assert_eq!(covs6.width(), 3);
        assert_eq!(covs6.get(0).unwrap().unwrap().get(GlyphId(5)), Some(0));
        assert_eq!(covs6.get(1).unwrap().unwrap().get(GlyphId(20)), Some(0));
        assert_eq!(covs6.get(2).unwrap_err(), ReadError::OutOfBounds);
    }

    // Out-of-bounds offset target returns Err(ReadError::OutOfBounds).
    let mut bad = fmt3.clone();
    bad[10] = 0x7F;
    bad[11] = 0xFF;
    let seq_bad = SequenceContext::new(&bad).unwrap();
    assert!(matches!(seq_bad, SequenceContext::Coverages { .. }));
    if let SequenceContext::Coverages {
        coverages: bad_c, ..
    } = seq_bad
    {
        assert_eq!(bad_c.get(2).unwrap_err(), ReadError::OutOfBounds);
    }
}
