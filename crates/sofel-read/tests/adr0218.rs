//! Root ADR 0218: the validator's reports on a table directory with 16 or
//! more records that is not in ascending order do not change. These are
//! the three fuzz inputs of `tests/fuzz-inputs/`: their directory
//! Warnings (`records_not_sorted` and `duplicate_table` with the tag
//! `sfnt`) and no `Error`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_read::sfnt::Sfnt;
use sofel_read::{Kind, Severity, validate};

/// The directory Warnings of `data` as (id, offset), and whether the
/// validator reports an `Error`.
fn directory_warnings(data: &[u8]) -> (Vec<(&'static str, u32)>, bool) {
    let s = Sfnt::new(data).unwrap();
    let mut found = Vec::new();
    let mut error = false;
    validate::sfnt(&s, &mut |d| {
        error |= d.severity == Severity::Error;
        if d.table == validate::DIRECTORY
            && matches!(
                d.kind,
                Kind::RecordsNotSorted { .. } | Kind::DuplicateTable { .. }
            )
        {
            assert_eq!(d.severity, Severity::Warning);
            found.push((d.kind.id(), d.offset));
        }
    });
    (found, error)
}

#[test]
fn adr0218_i1_duplicate_hmtx_directory_warnings() {
    let data = include_bytes!("fuzz-inputs/adr0218-diff-subset-duplicate-hmtx.bin");
    assert_eq!(Sfnt::new(data).unwrap().num_tables(), 22);
    assert_eq!(
        directory_warnings(data),
        (vec![("records_not_sorted", 12 + 16 * 14)], false)
    );
}

#[test]
fn adr0218_i1_cmap_missed_directory_warnings() {
    let data = include_bytes!("fuzz-inputs/adr0218-diff-shape-cmap-missed.bin");
    assert_eq!(Sfnt::new(data).unwrap().num_tables(), 17);
    assert_eq!(
        directory_warnings(data),
        (vec![("records_not_sorted", 12 + 16 * 12)], false)
    );
}

#[test]
fn adr0218_i1_head_missed_directory_warnings() {
    let data = include_bytes!("fuzz-inputs/adr0218-diff-shape-head-missed.bin");
    assert_eq!(Sfnt::new(data).unwrap().num_tables(), 19);
    assert_eq!(
        directory_warnings(data),
        (vec![("records_not_sorted", 12 + 16 * 14)], false)
    );
}
