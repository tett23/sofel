//! Root ADR 0230: `allowed_source_difference` checks root ADR 0218's
//! table directory condition before root ADR 0229's `seg_count_odd`.
//! HarfBuzz is the library of `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_font::Font;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Kind, Severity, validate};
use sofel_read_fuzz_hb::{
    Allowed, Compared, SubsetRequest, allowed_source_difference, compare_shape, compare_subset,
};

/// `crash-0f226cd57777b8ac2342b442d7267d29c89e767e` without its first six
/// bytes: 13 records in ascending order (root ADR 0230's table says 12)
/// and a cmap format 4 subtable with an odd segCountX2.
const ODD_SEGCOUNTX2: &[u8] =
    include_bytes!("../../crates/sofel-read/tests/fuzz-inputs/adr0229-cmap-odd-segcountx2.bin");

/// The tags of the zero-length records appended to the directory; `aaa0`
/// sorts before the font's last tags, so the directory is not ascending.
const EXTRA: [&[u8; 4]; 3] = [b"aaa0", b"aaa1", b"aaa2"];

/// [`ODD_SEGCOUNTX2`] with the three records of [`EXTRA`] appended to its
/// directory (16 records); the tables move by 48 bytes, unchanged.
fn unsorted_odd_segcountx2() -> Vec<u8> {
    let s = Sfnt::new(ODD_SEGCOUNTX2).unwrap();
    let n = usize::from(s.num_tables());
    let old_end = 12 + 16 * n;
    let new_end = old_end + 16 * EXTRA.len();
    let shift = (new_end - old_end) as u32;
    let mut out = ODD_SEGCOUNTX2[..12].to_vec();
    out[4..6].copy_from_slice(&((n + EXTRA.len()) as u16).to_be_bytes());
    for r in s.records() {
        out.extend_from_slice(&r.tag.0);
        out.extend_from_slice(&r.checksum.to_be_bytes());
        out.extend_from_slice(&(r.offset + shift).to_be_bytes());
        out.extend_from_slice(&r.length.to_be_bytes());
    }
    for tag in EXTRA {
        out.extend_from_slice(tag);
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(new_end as u32).to_be_bytes());
        out.extend_from_slice(&[0; 4]);
    }
    out.extend_from_slice(&ODD_SEGCOUNTX2[old_end..]);
    out
}

/// Whether the validator reports `seg_count_odd`, a directory Warning of
/// root ADR 0218, and an `Error`.
fn reports(data: &[u8]) -> (bool, bool, bool) {
    let (mut odd, mut directory, mut error) = (false, false, false);
    validate::sfnt(&Sfnt::new(data).unwrap(), &mut |d| {
        odd |= matches!(d.kind, Kind::SegCountOdd { .. });
        directory |= d.table == validate::DIRECTORY
            && matches!(
                d.kind,
                Kind::RecordsNotSorted { .. } | Kind::DuplicateTable { .. }
            );
        error |= d.severity == Severity::Error;
    });
    (odd, directory, error)
}

#[test]
fn adr0230_i1_unsorted_directory_wins_over_odd_segcountx2() {
    let data = unsorted_odd_segcountx2();
    assert_eq!(Sfnt::new(&data).unwrap().num_tables(), 16);
    assert_eq!(reports(&data), (true, true, false));
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::UnsortedTableDirectory)
    );
    let (request, _) = SubsetRequest::parse(&[0, 0, 0, 0, 0x7f, 0x5f]).unwrap();
    assert_eq!(compare_subset(&data, &request), Ok(Compared::Skipped));
    for text in [&b"A"[..], b" !\"#$%&ABCabc0123\x7f"] {
        assert_eq!(compare_shape(&data, text), Ok(Compared::Skipped));
    }
}

#[test]
fn adr0230_i2_odd_segcountx2_without_unsorted_directory() {
    assert_eq!(Sfnt::new(ODD_SEGCOUNTX2).unwrap().num_tables(), 13);
    assert_eq!(reports(ODD_SEGCOUNTX2), (true, false, false));
    let font = Font::new(ODD_SEGCOUNTX2, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::OddSegCountX2)
    );
}
