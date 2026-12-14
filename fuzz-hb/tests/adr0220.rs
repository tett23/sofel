//! Root ADR 0220: the `diff_shape` inputs whose shaping differed from
//! HarfBuzz because of a cmap version other than 0, an unsorted array of
//! encoding records or a head with a wrong magic number, and the minimal
//! reproductions of the ADR's investigation, now shape as HarfBuzz does.
//! The inputs are in `crates/sofel-font/tests/fuzz-inputs/` (see its
//! README.md); HarfBuzz is the library of `sh fuzz-hb/build-c.sh`.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;

use sofel_read_fuzz_hb::{Compared, compare_shape, parse_shape};

fn input(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/sofel-font/tests/fuzz-inputs")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn assert_same(name: &str) {
    let data = input(name);
    let (font, text) = parse_shape(&data).unwrap();
    assert!(!text.is_empty(), "{name}");
    assert_eq!(compare_shape(font, text), Ok(Compared::Same), "{name}");
}

#[test]
fn adr0220_i1_nonzero_cmap_version_shapes_as_harfbuzz() {
    assert_same("adr0220-fuzz-cmap-version.bin");
    assert_same("adr0220-min-cmap-version.bin");
}

#[test]
fn adr0220_i2_unsorted_records_shape_as_harfbuzz() {
    assert_same("adr0220-fuzz-unsorted-records.bin");
    assert_same("adr0220-min-unsorted-records.bin");
}

#[test]
fn adr0220_i5_bad_magic_number_shapes_as_harfbuzz() {
    assert_same("adr0220-fuzz-head-magic.bin");
    assert_same("adr0220-min-head-magic.bin");
}
