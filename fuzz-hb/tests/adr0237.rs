//! Root ADR 0237: differential shaping regression tests for the two
//! `diff_shape` inputs whose `cmap` format 4 subtables have two
//! overlapping segments (`segCount == 2`). HarfBuzz is the library of
//! `sh fuzz-hb/build-c.sh`.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;

use sofel_read_fuzz_hb::{Compared, compare_shape, hb_shape, parse_shape};

fn input(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/sofel-font/tests/fuzz-inputs")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn adr0237_a3_diff_shape_matches_harfbuzz() {
    for (name, expected_gid) in [
        ("adr0237-fuzz-cmap4-overlap-8ddab66b.bin", 257),
        ("adr0237-fuzz-cmap4-overlap-8324cd06.bin", 65),
    ] {
        let data = input(name);
        let (font, text) = parse_shape(&data).unwrap();
        assert!(!text.is_empty(), "{name}");
        let hb = hb_shape(font, text).unwrap();
        assert_eq!(hb.len(), 1, "{name}");
        assert_eq!(hb[0].glyph, expected_gid, "{name}");
        assert_eq!(compare_shape(font, text), Ok(Compared::Same), "{name}");
    }
}
