//! Root ADR 0218: the differential comparisons skip, before calling
//! HarfBuzz, a font whose table directory has 16 or more records and is
//! not in ascending order (`warning:unsorted_table_directory`). HarfBuzz
//! is the library of `sh fuzz-hb/build-c.sh`.
//!
//! The directories are built here as bytes: `build_sfnt` sorts the
//! records and rejects a repeated tag.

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

// The tables of the minimal reproduction of the ADR.
const HEAD: &str = "0001000000010000000000005f0f3cf50000080000000000000000000000000000000000000000000000000000000008000200000000";
const HHEA: &str = "000100000320ff38000004b00000000004b0000100000000000000000000000000000001";
const HMTX: &str = "04b0000000000000";
const MAXP: &str = "000050000003";
/// Format 4 mapping U+0041 to glyph 1 and U+0042 to glyph 2.
const CMAP: &str =
    "00000001000300010000000c00040020000000040004000100000042ffff00000041ffffffc0000100000000";
const DUMMY: &str = "00000000";
/// A name table of format 0 whose two records are not in ascending order
/// (name ids 2, then 1), both pointing at the same two-byte string.
const NAME_UNSORTED: &str = "00000002001e000300010409000200020000000300010409000100020000";

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// An sfnt with the tables in the given order: checksums and the binary
/// search fields are 0, and each table starts at a multiple of four.
fn sfnt(tables: &[(String, Vec<u8>)]) -> Vec<u8> {
    let n = tables.len();
    let mut out = vec![0, 1, 0, 0];
    out.extend_from_slice(&(n as u16).to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    let mut data = Vec::new();
    let start = 12 + 16 * n;
    for (tag, bytes) in tables {
        assert_eq!(tag.len(), 4);
        out.extend_from_slice(tag.as_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&((start + data.len()) as u32).to_be_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        data.extend_from_slice(bytes);
        while data.len() % 4 != 0 {
            data.push(0);
        }
    }
    out.extend_from_slice(&data);
    out
}

fn table(tag: &str, data: &str) -> (String, Vec<u8>) {
    (tag.to_string(), hex(data))
}

fn dummy(i: usize) -> (String, Vec<u8>) {
    table(&format!("x{i:03}"), DUMMY)
}

/// head, hhea, hmtx, maxp, the dummy tables `x000` on, `dummies` of them,
/// in ascending order.
fn sorted_core(dummies: impl IntoIterator<Item = usize>) -> Vec<(String, Vec<u8>)> {
    let mut tables = vec![
        table("head", HEAD),
        table("hhea", HHEA),
        table("hmtx", HMTX),
        table("maxp", MAXP),
    ];
    tables.extend(dummies.into_iter().map(dummy));
    tables
}

/// The minimal reproduction of the ADR with `dummies` dummy tables: cmap
/// last, the others in ascending order (`dummies` 11 gives
/// `table-records-16.ttf`).
fn cmap_last(dummies: usize) -> Vec<u8> {
    let mut tables = sorted_core(0..dummies);
    tables.push(table("cmap", CMAP));
    sfnt(&tables)
}

/// cmap first, then [`sorted_core`]: the whole directory is ascending
/// when the dummy tags are.
fn cmap_first(dummies: impl IntoIterator<Item = usize>) -> Vec<(String, Vec<u8>)> {
    let mut tables = vec![table("cmap", CMAP)];
    tables.extend(sorted_core(dummies));
    tables
}

/// The table directory diagnostics of the ADR (`records_not_sorted` and
/// `duplicate_table` with the tag `sfnt`) as (id, offset), and whether
/// the validator reports an `Error`.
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
            found.push((d.kind.id(), d.offset));
        }
    });
    (found, error)
}

fn tags_of(data: &[u8]) -> Vec<u32> {
    let s = Sfnt::new(data).unwrap();
    s.records().map(|r| u32::from_be_bytes(r.tag.0)).collect()
}

/// The linear lookup of the ADR: the first record with the tag.
fn linear(tags: &[u32], t: u32) -> Option<usize> {
    tags.iter().position(|&x| x == t)
}

/// The binary lookup of the ADR, as HarfBuzz's `hb_bsearch_impl`.
fn binary(tags: &[u32], t: u32) -> Option<usize> {
    let (mut lo, mut hi) = (0i64, tags.len() as i64 - 1);
    while lo <= hi {
        let mid = ((lo + hi) as u64 / 2) as i64;
        let m = tags[mid as usize];
        if t < m {
            hi = mid - 1;
        } else if t > m {
            lo = mid + 1;
        } else {
            return Some(mid as usize);
        }
    }
    None
}

/// HarfBuzz's `find_table_index`: linear under 16 records, binary from 16.
fn harfbuzz(tags: &[u32], t: u32) -> Option<usize> {
    if tags.len() < 16 {
        linear(tags, t)
    } else {
        binary(tags, t)
    }
}

/// Whether the directory has a tag that HarfBuzz's lookup finds at
/// another record than the linear lookup (or does not find).
fn has_mismatched_tag(tags: &[u32]) -> bool {
    tags.iter().any(|&t| harfbuzz(tags, t) != linear(tags, t))
}

/// Root ADR 0218 I6 on one directory: a mismatched tag implies 16 or more
/// records and a directory Warning.
fn check_i6(data: &[u8]) -> bool {
    let tags = tags_of(data);
    let mismatched = has_mismatched_tag(&tags);
    if mismatched {
        assert!(tags.len() >= 16, "{tags:x?}");
        let s = Sfnt::new(data).unwrap();
        let mut warned = false;
        validate::directory(&s, &mut |d| {
            warned |= matches!(
                d.kind,
                Kind::RecordsNotSorted { .. } | Kind::DuplicateTable { .. }
            );
        });
        assert!(warned, "{tags:x?}");
    }
    mismatched
}

fn subset_requests() -> Vec<SubsetRequest> {
    [
        [0u8, 0, 0, 0, 0x7f, 0x5f],
        [0, 0, 0, 0, 0, 0],
        [0, 1, 0, 1, 2, 0x21],
        [0x80, 0, 0, 0, 0x7f, 0x60],
    ]
    .iter()
    .map(|p| SubsetRequest::parse(p).unwrap().0)
    .collect()
}

const TEXTS: [&[u8]; 4] = [b"AB", b"A", b"", b"BA\xe3\x81\x82"];

/// Root ADR 0218 I2 and I4 on one font: the condition holds, so the
/// allowed difference is `UnsortedTableDirectory` and both comparisons
/// skip whatever the request or the text.
fn assert_skipped(data: &[u8]) {
    let (warnings, error) = directory_warnings(data);
    assert!(!warnings.is_empty());
    assert!(!error);
    assert!(Sfnt::new(data).unwrap().num_tables() >= 16);
    let font = Font::new(data, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::UnsortedTableDirectory)
    );
    for request in subset_requests() {
        assert_eq!(compare_subset(data, &request), Ok(Compared::Skipped));
    }
    for text in TEXTS {
        assert_eq!(compare_shape(data, text), Ok(Compared::Skipped));
    }
}

/// Root ADR 0218 I3 on one font: the condition does not hold and the
/// allowed difference is not `UnsortedTableDirectory`.
fn assert_not_condition(data: &[u8]) {
    if let Ok(font) = Font::new(data, 0) {
        assert_ne!(
            allowed_source_difference(&font),
            Some(Allowed::UnsortedTableDirectory)
        );
    }
}

#[test]
fn adr0218_i3_i5_i6_empty_and_single_record_directories() {
    // The results of the implementation before the ADR: the empty
    // directory does not open as a font; with head alone, both fail alike.
    for (tables, expected) in [
        (vec![], Compared::Skipped),
        (vec![table("head", HEAD)], Compared::Same),
    ] {
        let data = sfnt(&tables);
        assert!(!check_i6(&data));
        assert_eq!(directory_warnings(&data).0, vec![]);
        assert_not_condition(&data);
        assert_eq!(compare_subset(&data, &subset_requests()[0]), Ok(expected));
        assert_eq!(compare_shape(&data, b"AB"), Ok(expected));
    }
}

#[test]
fn adr0218_i3_i5_i6_fifteen_records_cmap_last_still_compares() {
    let data = cmap_last(10);
    assert_eq!(tags_of(&data).len(), 15);
    assert!(!check_i6(&data));
    assert_eq!(
        directory_warnings(&data),
        (vec![("records_not_sorted", 12 + 16 * 14)], false)
    );
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(allowed_source_difference(&font), None);
    assert_eq!(compare_shape(&data, b"AB"), Ok(Compared::Same));
}

#[test]
fn adr0218_i3_i5_i6_sixteen_sorted_records_still_compare() {
    let data = sfnt(&cmap_first(0..11));
    assert_eq!(tags_of(&data).len(), 16);
    assert!(!check_i6(&data));
    assert_eq!(directory_warnings(&data), (vec![], false));
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(allowed_source_difference(&font), None);
    assert_eq!(compare_shape(&data, b"AB"), Ok(Compared::Same));
}

#[test]
fn adr0218_i3_i5_unsorted_name_records_still_compare() {
    let mut tables = cmap_first(0..10);
    tables.insert(5, table("name", &format!("{NAME_UNSORTED}0041")));
    let data = sfnt(&tables);
    assert_eq!(tags_of(&data).len(), 16);
    assert_eq!(directory_warnings(&data), (vec![], false));
    let s = Sfnt::new(&data).unwrap();
    let mut name_not_sorted = false;
    validate::sfnt(&s, &mut |d| {
        name_not_sorted |= d.table.0 == *b"name" && matches!(d.kind, Kind::RecordsNotSorted { .. });
    });
    assert!(name_not_sorted);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(allowed_source_difference(&font), None);
    assert_eq!(compare_shape(&data, b"AB"), Ok(Compared::Same));
}

#[test]
fn adr0218_i2_i4_i6_sixteen_records_cmap_last_skips_both_comparisons() {
    let data = cmap_last(11);
    assert_eq!(data.len(), 464);
    assert!(check_i6(&data));
    assert_eq!(
        directory_warnings(&data),
        (vec![("records_not_sorted", 12 + 16 * 15)], false)
    );
    assert_skipped(&data);
}

#[test]
fn adr0218_i2_i4_i6_seventeen_records_cmap_last_skips_both_comparisons() {
    let data = cmap_last(12);
    assert!(check_i6(&data));
    assert_skipped(&data);
}

#[test]
fn adr0218_i2_i4_repeated_tag_after_sorted_records_skips() {
    // cmap, head, hhea, hmtx, maxp, x000 to x009, then x002 (record 7).
    let mut tables = cmap_first(0..10);
    tables.push(dummy(2));
    let data = sfnt(&tables);
    let tags = tags_of(&data);
    assert_eq!(tags.len(), 16);
    assert_eq!(tags[15], tags[7]);
    assert!(!check_i6(&data));
    assert_eq!(
        directory_warnings(&data).0,
        vec![("records_not_sorted", 12 + 16 * 15)]
    );
    assert_skipped(&data);
}

#[test]
fn adr0218_i2_i4_adjacent_repeated_tag_at_seven_skips() {
    // Records 7 and 8 are x002.
    let data = sfnt(&cmap_first([0, 1, 2, 2, 3, 4, 5, 6, 7, 8, 9]));
    let tags = tags_of(&data);
    assert_eq!(tags.len(), 16);
    assert_eq!(tags[7], tags[8]);
    assert!(!check_i6(&data));
    assert_eq!(
        directory_warnings(&data).0,
        vec![("duplicate_table", 12 + 16 * 8)]
    );
    assert_skipped(&data);
}

#[test]
fn adr0218_i2_i4_i6_adjacent_repeated_tag_at_eight_skips() {
    // Records 8 and 9 are x003; the binary lookup returns record 9.
    let data = sfnt(&cmap_first([0, 1, 2, 3, 3, 4, 5, 6, 7, 8, 9]));
    let tags = tags_of(&data);
    assert_eq!(tags.len(), 16);
    assert_eq!(tags[8], tags[9]);
    assert_eq!(binary(&tags, tags[8]), Some(9));
    assert!(check_i6(&data));
    assert_eq!(
        directory_warnings(&data).0,
        vec![("duplicate_table", 12 + 16 * 9)]
    );
    assert_skipped(&data);
}

/// A directory of zero-length records with the given tags, each pointing
/// at the end of the directory.
fn bare_directory(tags: &[u32]) -> Vec<u8> {
    let n = tags.len();
    let end = (12 + 16 * n) as u32;
    let mut out = vec![0, 1, 0, 0];
    out.extend_from_slice(&(n as u16).to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    for &t in tags {
        out.extend_from_slice(&t.to_be_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&end.to_be_bytes());
        out.extend_from_slice(&[0; 4]);
    }
    out
}

fn sorted_tags(n: usize) -> Vec<u32> {
    (0..n)
        .map(|i| u32::from_be_bytes(*format!("t{i:03}").as_bytes().first_chunk().unwrap()))
        .collect()
}

#[test]
fn adr0218_i6_swapped_records_have_mismatched_tags() {
    for n in 16..=20 {
        let sorted = sorted_tags(n);
        for i in 0..n {
            for j in i + 1..n {
                let mut tags = sorted.clone();
                tags.swap(i, j);
                assert!(check_i6(&bare_directory(&tags)), "{n} {i} {j}");
            }
        }
    }
}

#[test]
fn adr0218_i6_every_directory_of_two_tags() {
    let (a, b) = (u32::from_be_bytes(*b"aaaa"), u32::from_be_bytes(*b"bbbb"));
    let mut mismatched = 0usize;
    for n in 15..=17usize {
        for bits in 0u32..1 << n {
            let tags: Vec<u32> = (0..n)
                .map(|i| if bits >> i & 1 == 0 { a } else { b })
                .collect();
            mismatched += usize::from(check_i6(&bare_directory(&tags)));
        }
    }
    assert!(mismatched > 0);
}

/// The first six bytes of the `diff_subset` input of the font below.
const SUBSET_PREFIX: [u8; 6] = [0, 0, 0, 0, 0x7f, 0x5f];

/// `crash-a91159ca…` of `diff_subset` without its first six bytes: 22
/// records, `hmtx` at records 13 and 16.
const DUPLICATE_HMTX: &[u8] = include_bytes!(
    "../../crates/sofel-read/tests/fuzz-inputs/adr0218-diff-subset-duplicate-hmtx.bin"
);
/// The font of `crash-e389ebf1…` of `diff_shape`: 17 records, the
/// unknown tag `Vea\x07` at record 12.
const CMAP_MISSED: &[u8] =
    include_bytes!("../../crates/sofel-read/tests/fuzz-inputs/adr0218-diff-shape-cmap-missed.bin");
/// The font of `crash-e4e9e3c2…` of `diff_shape`: 19 records, `DFF ` at
/// record 14.
const HEAD_MISSED: &[u8] =
    include_bytes!("../../crates/sofel-read/tests/fuzz-inputs/adr0218-diff-shape-head-missed.bin");

#[test]
fn adr0218_i2_i4_i6_fuzz_inputs_skip_both_comparisons() {
    let (request, _) = SubsetRequest::parse(&SUBSET_PREFIX).unwrap();
    assert_eq!(
        compare_subset(DUPLICATE_HMTX, &request),
        Ok(Compared::Skipped)
    );
    // The text of both diff_shape inputs is `A`.
    assert_eq!(compare_shape(CMAP_MISSED, b"A"), Ok(Compared::Skipped));
    assert_eq!(compare_shape(HEAD_MISSED, b"A"), Ok(Compared::Skipped));
    for data in [DUPLICATE_HMTX, CMAP_MISSED, HEAD_MISSED] {
        assert!(check_i6(data));
        assert_skipped(data);
    }
}
