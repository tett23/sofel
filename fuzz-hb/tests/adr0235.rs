//! Root ADR 0235 A3: CFF2 subroutine call tracing stops at `return` or
//! `endchar` and truncates unreachable trailing bytes, so `compare_subset`
//! returns `Compared::Same` on `crash-b79a0a23` and its minimal synthetic
//! reproduction. HarfBuzz is the library of `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::path::PathBuf;

use sofel_font::{Font, HbCff2};
use sofel_read_fuzz_hb::{Compared, SubsetRequest, check_diff_subset, compare_subset, hb_subset};

const FUZZ_SUBR_ENDCHAR: &[u8] = include_bytes!(
    "../../crates/sofel-subset/tests/fuzz-inputs/adr0235-fuzz-cff2-subr-endchar.bin"
);

/// The first six bytes of `crash-b79a0a23024d509256d8f90f9ccc59362a269b2b`:
/// flags 0, glyphs 0 to 127, U+0020 to U+007F.
const PREFIX: [u8; 6] = [0, 0, 0, 0, 0x7f, 0x5f];

/// The six bytes in which `crash-b79a0a23` (without its 6-byte prefix)
/// differs from HarfBuzz's `AdobeVFPrototype.ac.nohints.otf`: offset,
/// original byte, mutated byte.
const CRASH_PATCH: [(usize, u8, u8); 6] = [
    (1928, 0x00, 0x45),
    (1929, 0x6f, 0x42),
    (1930, 0x00, 0x44),
    (1931, 0x62, 0x54),
    (3714, 0x31, 0x30),
    (3754, 0x0a, 0x0e),
];

fn testdata() -> PathBuf {
    std::env::var_os("SOFEL_TESTDATA").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/testdata"),
        PathBuf::from,
    )
}

fn crash_b79a0a23_font() -> Option<Vec<u8>> {
    let path = testdata().join("harfbuzz/test/api/fonts/AdobeVFPrototype.ac.nohints.otf");
    let mut bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            assert!(
                std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                "missing {}; run scripts/fetch-testdata.sh",
                path.display()
            );
            eprintln!("missing {}; skipped", path.display());
            return None;
        }
    };
    for &(at, before, after) in &CRASH_PATCH {
        assert_eq!(bytes[at], before, "byte {at}");
        bytes[at] = after;
    }
    Some(bytes)
}

#[test]
fn adr0235_a3_diff_subset_matches_harfbuzz() {
    let (request, _) = SubsetRequest::parse(&PREFIX).unwrap();
    assert_eq!(
        compare_subset(FUZZ_SUBR_ENDCHAR, &request),
        Ok(Compared::Same)
    );
    check_diff_subset(&[PREFIX.as_slice(), FUZZ_SUBR_ENDCHAR].concat());

    let Some(crash) = crash_b79a0a23_font() else {
        return;
    };
    let hb_out = hb_subset(&crash, &request).unwrap();
    assert_eq!(hb_out.len(), 4284);
    let hb_font = Font::new(&hb_out, 0).unwrap();
    let hb_cff2 = HbCff2::new(&hb_font).unwrap();
    assert_eq!(hb_cff2.private(0).0.get(49).map(<[u8]>::len), Some(430));
    assert_eq!(compare_subset(&crash, &request), Ok(Compared::Same));
    check_diff_subset(&[PREFIX.as_slice(), &crash].concat());
    let (no_hinting, _) = SubsetRequest::parse(&[0, 1, 0, 0, 0x7f, 0x5f]).unwrap();
    assert_eq!(compare_subset(&crash, &no_hinting), Ok(Compared::Same));
}
