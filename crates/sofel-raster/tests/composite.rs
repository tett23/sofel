//! ADR 0168: `composite_span` against `composite_pixel` called for each
//! pixel, as the COLRv1 PopGroup loop did before.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]

use sofel_geom::CompositeMode;
use sofel_raster::{composite_pixel, composite_span};

/// The PopGroup loop before ADR 0168.
fn old_span(dst: &mut [[u8; 4]], src: &[[u8; 4]], mode: CompositeMode) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d = composite_pixel(*s, *d, mode, f32::sqrt);
    }
}

/// Pixels with the alpha edges 0, 1, 254 and 255 among them; the even
/// ones are premultiplied (each color at most the alpha), the odd ones
/// any bytes.
fn pixels(state: &mut u64, n: usize) -> Vec<[u8; 4]> {
    let mut byte = || {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        (*state >> 32) as u8
    };
    let edges = [0u8, 1, 254, 255];
    (0..n)
        .map(|i| {
            let a = if i % 3 == 0 { edges[i / 3 % 4] } else { byte() };
            let c = |v: u8| {
                if i % 2 == 1 {
                    v
                } else {
                    u8::try_from(u16::from(v) % (u16::from(a) + 1)).unwrap_or(0)
                }
            };
            [c(byte()), c(byte()), c(byte()), a]
        })
        .collect()
}

#[test]
fn adr0168_i1_composite_span_matches_composite_pixel() {
    let mut state = 0x853c_49e6_748f_ea9bu64;
    for mode in (0..=u8::MAX).map_while(CompositeMode::from_u8) {
        for n in [0usize, 1, 3, 4, 15, 16, 17, 64, 257] {
            let src = pixels(&mut state, n);
            let dst = pixels(&mut state, n);
            let mut old = dst.clone();
            old_span(&mut old, &src, mode);
            let mut new = dst;
            composite_span(&mut new, &src, mode, f32::sqrt);
            assert_eq!(old, new, "{mode:?} {n}");
        }
    }
}

#[test]
fn adr0168_i1_composite_span_keeps_pixels_past_the_source() {
    let mut state = 7u64;
    for mode in (0..=u8::MAX).map_while(CompositeMode::from_u8) {
        let src = pixels(&mut state, 5);
        let dst = pixels(&mut state, 9);
        let mut old = dst.clone();
        old_span(&mut old, &src, mode);
        let mut new = dst;
        composite_span(&mut new, &src, mode, f32::sqrt);
        assert_eq!(old, new, "{mode:?}");
    }
}
