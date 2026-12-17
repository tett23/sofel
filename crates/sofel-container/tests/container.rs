//! Root ADR 0107: unwrapping outer containers outside `sofel-font`.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

#[path = "support/inputs.rs"]
mod inputs;

use std::borrow::Cow;
use std::path::{Path, PathBuf};

const MAX_FONT_BYTES: usize = 0x7fff_ffff;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn unwrap(data: &[u8], limit: usize) -> Result<Vec<u8>, (usize, &'static str)> {
    sofel_container::unwrap(data, limit).map_err(|e| (e.offset, e.reason))
}

#[test]
fn adr0107_i2_unwrapped_input_is_returned_unchanged() {
    let mut plain: Vec<Vec<u8>> = vec![Vec::new(), vec![0x1f], b"BZ".to_vec(), b"wOF".to_vec()];
    plain.extend(
        inputs::reference_fonts(&repo())
            .into_iter()
            .map(|(_, bytes)| bytes),
    );
    for bytes in plain {
        assert_eq!(unwrap(&bytes, MAX_FONT_BYTES), Ok(bytes.clone()));
        assert_eq!(unwrap(&bytes, bytes.len()), Ok(bytes));
    }
}

#[test]
fn adr0107_i3_every_wrapper_unwraps_to_the_font() {
    for (name, wrapped, font) in inputs::wrapped_fonts(&repo()) {
        let unwrapped = unwrap(&wrapped, MAX_FONT_BYTES).unwrap();
        if let Some(font) = font {
            assert_eq!(unwrapped, font, "{name}");
        } else {
            // A WOFF2 rebuilds the sfnt; the same bytes come out of both.
            assert_eq!(unwrap(&unwrapped, MAX_FONT_BYTES), Ok(unwrapped.clone()));
            assert!(unwrapped.starts_with(&[0, 1, 0, 0]), "{name}");
        }
    }
}

#[test]
fn adr0107_i4_results_match_the_former_cli_unpack() {
    let expected = std::fs::read_to_string(
        repo().join("crates/sofel-container/tests/data/adr0107-i4-expected.txt"),
    )
    .unwrap();
    let inputs = inputs::i4_inputs(&repo());
    assert_eq!(inputs.len(), expected.lines().count());
    for ((name, bytes), line) in inputs.iter().zip(expected.lines()) {
        assert_eq!(
            inputs::line(name, unwrap(bytes, MAX_FONT_BYTES)),
            line,
            "{name}"
        );
    }
}

#[test]
fn adr0108_i3_output_limit_is_inclusive() {
    // One wrapper: a WOFF inside gzip passes the limit at both stages.
    for (name, wrapped, _) in inputs::wrapped_fonts(&repo())
        .into_iter()
        .filter(|(name, _, _)| !name.contains(".woff") || !name.ends_with(".gz"))
    {
        let font = unwrap(&wrapped, MAX_FONT_BYTES).unwrap();
        let n = font.len();
        assert_eq!(unwrap(&wrapped, n), Ok(font), "{name}");
        let error = unwrap(&wrapped, n - 1).unwrap_err();
        assert!(
            error.1.contains("limit") || error.1.contains("exceeds"),
            "{name}: {error:?}"
        );
    }
}

#[test]
fn adr0108_i4_input_without_a_wrapper_is_returned_whatever_the_limit() {
    let plain = b"0123456789".to_vec();
    assert_eq!(unwrap(&plain, 5), Ok(plain.clone()));
    assert_eq!(unwrap(&plain, 0), Ok(plain.clone()));
    assert_eq!(unwrap(&plain, plain.len()), Ok(plain));
}

#[test]
fn adr0244_i1_unwrap_cow_borrows_uncompressed_and_matches_owned() {
    let mut plain: Vec<Vec<u8>> = vec![
        Vec::new(),
        vec![0x1f],
        b"BZ".to_vec(),
        b"wOF".to_vec(),
        b"ttcf\x00\x01\x00\x00\x00\x00\x00\x00".to_vec(),
        b"OTTO\x00\x01\x00\x10".to_vec(),
        b"broken arbitrary bytes".to_vec(),
    ];
    plain.extend(
        inputs::reference_fonts(&repo())
            .into_iter()
            .map(|(_, bytes)| bytes),
    );
    for bytes in &plain {
        for limit in [0usize, 5, 10, bytes.len(), MAX_FONT_BYTES] {
            let cow = sofel_container::unwrap_cow(bytes, limit).unwrap();
            assert!(
                matches!(cow, Cow::Borrowed(borrowed) if core::ptr::eq(borrowed.as_ptr(), bytes.as_ptr()) && borrowed.len() == bytes.len()),
                "expected Cow::Borrowed for limit={limit}"
            );
        }
    }

    for (name, wrapped, _) in inputs::wrapped_fonts(&repo()) {
        let expected = sofel_container::unwrap(&wrapped, MAX_FONT_BYTES).unwrap();
        let cow = sofel_container::unwrap_cow(&wrapped, MAX_FONT_BYTES).unwrap();
        assert!(matches!(cow, Cow::Owned(_)), "{name}");
        assert_eq!(cow.as_ref(), expected.as_slice(), "{name}");
        let limit_err = sofel_container::unwrap(&wrapped, expected.len() - 1).unwrap_err();
        let cow_err = sofel_container::unwrap_cow(&wrapped, expected.len() - 1).unwrap_err();
        assert_eq!(cow_err, limit_err, "{name}");
    }

    for (name, bytes) in inputs::i4_inputs(&repo()) {
        let owned = sofel_container::unwrap(&bytes, MAX_FONT_BYTES);
        let cow = sofel_container::unwrap_cow(&bytes, MAX_FONT_BYTES);
        assert_eq!(
            cow.as_ref().map(|v| v.as_ref()),
            owned.as_ref().map(|v| v.as_slice()),
            "{name}"
        );
    }
}
